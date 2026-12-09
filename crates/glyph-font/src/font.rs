//! The complete Glyph font model, variable instancing, and SFNT writer/parser.

use std::collections::{BTreeMap, BTreeSet};

use glyph_geometry::error::MAX_CONTOUR_POINTS;
use glyph_geometry::Contour;

use crate::cmap::Cmap;
use crate::error::{FontError, MAX_AXES, MAX_GLYPHS, MAX_GLYPH_CONTOURS, MAX_GLYPH_POINTS};
use crate::gdef::{parse_gdef, write_gdef, Gdef};
use crate::glyf::{parse_glyf, parse_loca, write_glyf, write_loca, GlyphPoints};
use crate::gpos::{parse_gpos, write_gpos};
use crate::gsub::{parse_gsub, write_gsub};
use crate::kern::Kerning;
use crate::layout::{Layout, LOOKUP_FLAG_USE_MARK_FILTERING_SET};
use crate::metrics::{
    parse_os2, write_os2, FontMetrics, HeadTable, HheaTable, Hmtx, MaxpTable,
    DEFAULT_CREATED,
};
use crate::name::{
    NameTable, NAME_FAMILY, NAME_FULL, NAME_POSTSCRIPT, NAME_SUBFAMILY, NAME_TYPO_FAMILY,
    NAME_TYPO_SUBFAMILY, NAME_UNIQUE, NAME_VERSION,
};
use crate::post::PostTable;
use crate::sfnt::{tag, SfntFile, Tag, FLAVOR_TRUETYPE};
use crate::var::{
    parse_fvar, parse_gvar, write_fvar, write_gvar, Fvar, Gvar, PHANTOM_POINTS,
};

pub const OUTLINE_TOLERANCE: f64 = 0.25;

#[derive(Clone, Debug, PartialEq)]
pub struct Glyph {
    pub name: String,
    pub advance: u16,
    pub left_side_bearing: i16,
    pub contours: Vec<Contour>,
}

impl Glyph {
    #[must_use]
    pub fn new(name: impl Into<String>, advance: u16) -> Self {
        Self {
            name: name.into(),
            advance,
            left_side_bearing: 0,
            contours: Vec::new(),
        }
    }

    #[must_use]
    pub fn bounds(&self) -> glyph_geometry::Bounds {
        let mut bounds = glyph_geometry::Bounds::EMPTY;
        for contour in &self.contours {
            bounds.include_bounds(contour.bounds());
        }
        bounds
    }

    pub fn validate(&self, glyph_index: usize) -> Result<(), FontError> {
        if self.name.is_empty() || self.name.len() > 255 {
            return Err(FontError::Malformed("glyph name length is invalid"));
        }
        if !self.name.is_ascii() {
            return Err(FontError::Unsupported("non-ASCII glyph name"));
        }
        if self.contours.len() > MAX_GLYPH_CONTOURS {
            return Err(FontError::LimitExceeded {
                what: "glyph contours",
                limit: MAX_GLYPH_CONTOURS,
            });
        }
        let mut points = 0usize;
        for contour in &self.contours {
            contour.validate()?;
            if !contour.closed {
                return Err(FontError::Unsupported(
                    "open contours cannot be stored in a font",
                ));
            }
            points = points
                .checked_add(contour.point_count())
                .ok_or(FontError::Malformed("glyph point count overflow"))?;
        }
        if points > MAX_GLYPH_POINTS {
            return Err(FontError::LimitExceeded {
                what: "glyph points",
                limit: MAX_GLYPH_POINTS,
            });
        }
        let _ = glyph_index;
        Ok(())
    }

    pub fn to_font_points(&self, tolerance: f64) -> Result<GlyphPoints, FontError> {
        let mut points = Vec::with_capacity(self.contours.len());
        for contour in &self.contours {
            points.push(contour.to_font_points(tolerance, MAX_CONTOUR_POINTS)?);
        }
        Ok(points)
    }

    pub fn point_count(&self) -> Result<usize, FontError> {
        let points = self.to_font_points(OUTLINE_TOLERANCE)?;
        Ok(points.iter().map(Vec::len).sum())
    }

    pub fn from_font_points(
        name: impl Into<String>,
        advance: u16,
        left_side_bearing: i16,
        points: &GlyphPoints,
    ) -> Result<Glyph, FontError> {
        let mut contours = Vec::with_capacity(points.len());
        for contour_points in points {
            contours.push(Contour::from_font_points(contour_points)?);
        }
        Ok(Glyph {
            name: name.into(),
            advance,
            left_side_bearing,
            contours,
        })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Font {
    pub metrics: FontMetrics,
    pub names: NameTable,
    pub glyphs: Vec<Glyph>,
    pub cmap: Cmap,
    pub kerning: Kerning,
    pub gdef: Gdef,
    pub gsub: Layout,
    pub gpos: Layout,
    pub fvar: Fvar,
    pub gvar: Gvar,
}

impl Font {
    #[must_use]
    pub fn new(family: impl Into<String>) -> Self {
        let family = family.into();
        let mut names = NameTable::new();
        names.set(NAME_FAMILY, family.clone());
        names.set(NAME_SUBFAMILY, "Regular");
        names.set(NAME_UNIQUE, format!("{family} Regular 1.000"));
        names.set(NAME_FULL, format!("{family} Regular"));
        names.set(NAME_VERSION, "Version 1.000");
        names.set(
            NAME_POSTSCRIPT,
            family
                .chars()
                .filter(|ch| ch.is_ascii_alphanumeric())
                .collect::<String>(),
        );
        names.set(NAME_TYPO_FAMILY, family);
        names.set(NAME_TYPO_SUBFAMILY, "Regular");
        Self {
            metrics: FontMetrics::default(),
            names,
            glyphs: vec![Glyph::new(".notdef", 500)],
            cmap: Cmap::new(),
            kerning: Kerning::new(),
            gdef: Gdef::default(),
            gsub: Layout::default(),
            gpos: Layout::default(),
            fvar: Fvar::default(),
            gvar: Gvar::default(),
        }
    }

    pub fn add_glyph(&mut self, glyph: Glyph) -> u16 {
        let index = self.glyphs.len() as u16;
        self.glyphs.push(glyph);
        index
    }

    pub fn map(&mut self, ch: char, glyph: u16) {
        self.cmap.insert(ch, glyph);
    }

    #[must_use]
    pub fn glyph(&self, index: u16) -> Option<&Glyph> {
        self.glyphs.get(index as usize)
    }

    #[must_use]
    pub fn glyph_index(&self, ch: char) -> u16 {
        self.cmap.lookup(ch).unwrap_or(0)
    }

    pub fn validate(&self) -> Result<(), FontError> {
        self.metrics.validate()?;
        self.names.validate()?;
        if self.glyphs.is_empty() {
            return Err(FontError::Malformed("font has no glyphs"));
        }
        if self.glyphs.len() > MAX_GLYPHS {
            return Err(FontError::LimitExceeded {
                what: "glyphs",
                limit: MAX_GLYPHS,
            });
        }
        let mut names = BTreeSet::new();
        for (index, glyph) in self.glyphs.iter().enumerate() {
            glyph.validate(index)?;
            if !names.insert(glyph.name.clone()) {
                return Err(FontError::Malformed("duplicate glyph name"));
            }
        }
        self.cmap.validate(self.glyphs.len())?;
        self.kerning.validate(self.glyphs.len())?;
        self.gdef.validate(self.glyphs.len())?;
        self.gsub.validate(self.glyphs.len())?;
        self.gpos.validate(self.glyphs.len())?;
        if self.fvar.axes.len() > MAX_AXES {
            return Err(FontError::LimitExceeded {
                what: "variation axes",
                limit: MAX_AXES,
            });
        }
        self.fvar.validate()?;
        for layout in [&self.gsub, &self.gpos] {
            for lookup in &layout.lookups {
                if lookup.flags & LOOKUP_FLAG_USE_MARK_FILTERING_SET != 0 {
                    if let Some(set) = lookup.mark_filtering_set {
                        if set as usize >= self.gdef.mark_glyph_sets.len() {
                            return Err(FontError::Malformed(
                                "lookup mark filtering set is not defined in GDEF",
                            ));
                        }
                    }
                }
            }
        }
        if !self.gvar.is_empty() || !self.fvar.axes.is_empty() {
            let point_counts = self.point_counts()?;
            if self.gvar.glyphs.len() != self.glyphs.len() {
                return Err(FontError::Malformed(
                    "gvar glyph count does not match the font glyph count",
                ));
            }
            self.gvar.validate(self.fvar.axes.len(), &point_counts)?;
        }
        Ok(())
    }

    pub fn point_counts(&self) -> Result<Vec<usize>, FontError> {
        self.glyphs
            .iter()
            .map(|glyph| glyph.point_count())
            .collect()
    }

    #[must_use]
    pub fn normalized_location(&self, coordinates: &[(Tag, f64)]) -> Vec<f64> {
        self.fvar.normalized(coordinates)
    }

    /// Apply variation deltas to one glyph at a normalized location. The
    /// returned points preserve contour boundaries.
    pub fn instance_glyph_points(
        &self,
        glyph_index: u16,
        normalized: &[f64],
    ) -> Result<GlyphPoints, FontError> {
        let glyph = self
            .glyph(glyph_index)
            .ok_or(FontError::Malformed("glyph index out of range"))?;
        let mut points = glyph.to_font_points(OUTLINE_TOLERANCE)?;
        if normalized.iter().all(|value| value.abs() < 1e-9) {
            return Ok(points);
        }
        let deltas = self.gvar.glyph_delta(glyph_index as usize, normalized);
        if deltas.is_empty() {
            return Ok(points);
        }
        let total: usize = points.iter().map(Vec::len).sum();
        if deltas.len() != total + PHANTOM_POINTS {
            return Err(FontError::Malformed(
                "gvar deltas do not match the glyph point count",
            ));
        }
        let mut index = 0usize;
        for contour in &mut points {
            for point in contour {
                let delta = deltas[index];
                point.point.x =
                    (point.point.x + f64::from(delta.x)).clamp(-32_768.0, 32_767.0);
                point.point.y =
                    (point.point.y + f64::from(delta.y)).clamp(-32_768.0, 32_767.0);
                index += 1;
            }
        }
        Ok(points)
    }

    pub fn instance_outline(
        &self,
        glyph_index: u16,
        coordinates: &[(Tag, f64)],
    ) -> Result<Vec<Contour>, FontError> {
        let normalized = self.normalized_location(coordinates);
        let points = self.instance_glyph_points(glyph_index, &normalized)?;
        let mut contours = Vec::with_capacity(points.len());
        for contour in &points {
            contours.push(Contour::from_font_points(contour)?);
        }
        Ok(contours)
    }

    /// Instance advance width. Phantom point 1 carries the left side bearing
    /// and phantom point 2 carries `lsb + advance`, matching Glyph's writer.
    pub fn instance_advance(&self, glyph_index: u16, coordinates: &[(Tag, f64)]) -> u16 {
        let glyph = match self.glyph(glyph_index) {
            Some(glyph) => glyph,
            None => return 0,
        };
        let normalized = self.normalized_location(coordinates);
        let Some(points) = glyph.to_font_points(OUTLINE_TOLERANCE).ok() else {
            return glyph.advance;
        };
        let total: usize = points.iter().map(Vec::len).sum();
        let deltas = self.gvar.glyph_delta(glyph_index as usize, &normalized);
        if deltas.len() != total + PHANTOM_POINTS {
            return glyph.advance;
        }
        let delta_lsb = i32::from(deltas[total].x);
        let delta_advance = i32::from(deltas[total + 1].x) - delta_lsb;
        (i32::from(glyph.advance) + delta_advance).clamp(0, 65_535) as u16
    }

    pub fn instance_lsb(&self, glyph_index: u16, coordinates: &[(Tag, f64)]) -> i16 {
        let glyph = match self.glyph(glyph_index) {
            Some(glyph) => glyph,
            None => return 0,
        };
        let normalized = self.normalized_location(coordinates);
        let Some(points) = glyph.to_font_points(OUTLINE_TOLERANCE).ok() else {
            return glyph.left_side_bearing;
        };
        let total: usize = points.iter().map(Vec::len).sum();
        let deltas = self.gvar.glyph_delta(glyph_index as usize, &normalized);
        if deltas.len() != total + PHANTOM_POINTS {
            return glyph.left_side_bearing;
        }
        (i32::from(glyph.left_side_bearing) + i32::from(deltas[total].x))
            .clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16
    }

    pub fn to_bytes(&self) -> Result<Vec<u8>, FontError> {
        write_font(self)
    }

    pub fn parse(bytes: &[u8]) -> Result<Font, FontError> {
        parse_font(bytes)
    }
}

fn ensure_default_names(names: &mut NameTable) {
    let family = names.family().to_string();
    if names.get(NAME_SUBFAMILY).is_none() {
        names.set(NAME_SUBFAMILY, "Regular");
    }
    let subfamily = names.get(NAME_SUBFAMILY).unwrap_or("Regular").to_string();
    if names.get(NAME_UNIQUE).is_none() {
        names.set(NAME_UNIQUE, format!("{family} {subfamily} 1.000"));
    }
    if names.get(NAME_FULL).is_none() {
        names.set(NAME_FULL, format!("{family} {subfamily}"));
    }
    if names.get(NAME_VERSION).is_none() {
        names.set(NAME_VERSION, "Version 1.000");
    }
    if names.get(NAME_POSTSCRIPT).is_none() {
        let postscript: String = format!("{family}{subfamily}")
            .chars()
            .filter(|ch| ch.is_ascii_alphanumeric())
            .collect();
        names.set(NAME_POSTSCRIPT, postscript);
    }
    if names.get(NAME_TYPO_FAMILY).is_none() {
        names.set(NAME_TYPO_FAMILY, family);
    }
    if names.get(NAME_TYPO_SUBFAMILY).is_none() {
        names.set(NAME_TYPO_SUBFAMILY, subfamily);
    }
}

fn ensure_name_id(names: &mut NameTable, desired: u16, name: &str, start: u16) -> u16 {
    if desired != 0 && names.get(desired).is_none() {
        names.set(desired, name);
        return desired;
    }
    if desired != 0 {
        return desired;
    }
    let mut id = start;
    while names.get(id).is_some() && id < u16::MAX {
        id += 1;
    }
    names.set(id, name);
    id
}

fn resolve_fvar(font: &Font, names: &mut NameTable) -> Fvar {
    let mut fvar = font.fvar.clone();
    for (index, axis) in fvar.axes.iter_mut().enumerate() {
        let start = 256u16.saturating_add(index as u16);
        let name = if axis.name.trim().is_empty() {
            crate::sfnt::tag_string(axis.tag)
        } else {
            axis.name.clone()
        };
        axis.name_id = ensure_name_id(names, axis.name_id, &name, start);
        axis.name = name;
    }
    for (index, instance) in fvar.instances.iter_mut().enumerate() {
        let start = 320u16.saturating_add(index as u16);
        let name = if instance.name.trim().is_empty() {
            format!("Instance {}", index + 1)
        } else {
            instance.name.clone()
        };
        instance.name_id = ensure_name_id(names, instance.name_id, &name, start);
        instance.name = name;
    }
    fvar
}

pub fn write_font(font: &Font) -> Result<Vec<u8>, FontError> {
    font.validate()?;
    let mut names = font.names.clone();
    ensure_default_names(&mut names);
    let fvar = resolve_fvar(font, &mut names);

    let mut glyph_points = Vec::with_capacity(font.glyphs.len());
    for glyph in &font.glyphs {
        glyph_points.push(glyph.to_font_points(OUTLINE_TOLERANCE)?);
    }
    let point_counts: Vec<usize> = glyph_points
        .iter()
        .map(|points| points.iter().map(Vec::len).sum())
        .collect();
    if fvar.axes.is_empty() {
        if !font.gvar.is_empty() {
            return Err(FontError::Malformed("gvar requires fvar axes"));
        }
    } else {
        if font.gvar.glyphs.len() != font.glyphs.len() {
            return Err(FontError::Malformed("gvar glyph count mismatch"));
        }
        font.gvar.validate(fvar.axes.len(), &point_counts)?;
    }

    let (glyf, loca) = write_glyf(&glyph_points)?;
    let loca_bytes = write_loca(&loca);
    let cmap_bytes = font.cmap.write()?;
    let hmtx = Hmtx {
        advances: font.glyphs.iter().map(|glyph| glyph.advance).collect(),
        left_side_bearings: font
            .glyphs
            .iter()
            .map(|glyph| glyph.left_side_bearing)
            .collect(),
    };
    let (hmtx_bytes, number_of_hmetrics) = hmtx.write()?;

    let mut bbox = glyph_geometry::Bounds::EMPTY;
    let mut max_points = 0usize;
    let mut max_contours = 0usize;
    let mut advance_max = 0u16;
    let mut min_lsb = i32::MAX;
    let mut min_rsb = i32::MAX;
    let mut max_extent = i32::MIN;
    for (index, glyph) in font.glyphs.iter().enumerate() {
        let bounds = glyph.bounds();
        bbox.include_bounds(bounds);
        max_points =
            max_points.max(glyph_points[index].iter().map(Vec::len).sum::<usize>());
        max_contours = max_contours.max(glyph.contours.len());
        advance_max = advance_max.max(glyph.advance);
        if !bounds.is_empty() {
            let width = (bounds.max_x - bounds.min_x).round() as i32;
            let lsb = i32::from(glyph.left_side_bearing);
            min_lsb = min_lsb.min(lsb);
            min_rsb = min_rsb.min(i32::from(glyph.advance) - lsb - width);
            max_extent = max_extent.max(lsb + width);
        }
    }
    let bounds = bbox.round_outward().unwrap_or([0, 0, 0, 0]);
    let head = HeadTable {
        font_revision: font.metrics.revision,
        flags: 0x0003,
        units_per_em: font.metrics.units_per_em,
        created: DEFAULT_CREATED,
        modified: DEFAULT_CREATED,
        x_min: bounds[0].clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16,
        y_min: bounds[1].clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16,
        x_max: bounds[2].clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16,
        y_max: bounds[3].clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16,
        mac_style: mac_style(&font.metrics),
        lowest_rec_ppem: 8,
        index_to_loc_format: 1,
    };
    let hhea = HheaTable {
        ascender: font.metrics.ascender,
        descender: font.metrics.descender,
        line_gap: font.metrics.line_gap,
        advance_width_max: advance_max,
        min_left_side_bearing: if min_lsb == i32::MAX {
            0
        } else {
            min_lsb.clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16
        },
        min_right_side_bearing: if min_rsb == i32::MAX {
            0
        } else {
            min_rsb.clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16
        },
        x_max_extent: if max_extent == i32::MIN {
            0
        } else {
            max_extent.clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16
        },
        caret_offset: 0,
        number_of_hmetrics,
    };
    let maxp = MaxpTable {
        num_glyphs: font.glyphs.len() as u16,
        max_points: max_points.min(u16::MAX as usize) as u16,
        max_contours: max_contours.min(u16::MAX as usize) as u16,
    };
    let post = PostTable {
        italic_angle: font.metrics.italic_angle,
        underline_position: font.metrics.underline_position,
        underline_thickness: font.metrics.underline_thickness,
        glyph_names: font.glyphs.iter().map(|glyph| glyph.name.clone()).collect(),
    };
    let first_char = font
        .cmap
        .mappings
        .keys()
        .map(|ch| *ch as u32)
        .min()
        .unwrap_or(0)
        .min(u32::from(u16::MAX)) as u16;
    let last_char = font
        .cmap
        .mappings
        .keys()
        .map(|ch| *ch as u32)
        .max()
        .unwrap_or(0)
        .min(u32::from(u16::MAX)) as u16;

    let mut tables: BTreeMap<Tag, Vec<u8>> = BTreeMap::new();
    tables.insert(tag(b"head"), head.write());
    tables.insert(tag(b"hhea"), hhea.write());
    tables.insert(tag(b"maxp"), maxp.write());
    tables.insert(tag(b"hmtx"), hmtx_bytes);
    tables.insert(tag(b"cmap"), cmap_bytes);
    tables.insert(tag(b"loca"), loca_bytes);
    tables.insert(tag(b"glyf"), glyf);
    tables.insert(tag(b"name"), names.write()?);
    tables.insert(tag(b"post"), post.write()?);
    tables.insert(
        tag(b"OS/2"),
        write_os2(&font.metrics, first_char, last_char),
    );
    if !font.kerning.pairs.is_empty() {
        tables.insert(tag(b"kern"), font.kerning.write()?);
    }
    if !font.gdef.is_empty() {
        tables.insert(tag(b"GDEF"), write_gdef(&font.gdef)?);
    }
    if !font.gsub.lookups.is_empty() || !font.gsub.scripts.is_empty() {
        tables.insert(tag(b"GSUB"), write_gsub(&font.gsub, font.glyphs.len())?);
    }
    if !font.gpos.lookups.is_empty() || !font.gpos.scripts.is_empty() {
        tables.insert(tag(b"GPOS"), write_gpos(&font.gpos, font.glyphs.len())?);
    }
    if !fvar.axes.is_empty() {
        let fvar_bytes = {
            let local = fvar.clone();
            local.validate()?;
            write_fvar(&local)?
        };
        tables.insert(tag(b"fvar"), fvar_bytes);
        if !font.gvar.is_empty() {
            tables.insert(
                tag(b"gvar"),
                write_gvar(&font.gvar, fvar.axes.len(), &point_counts)?,
            );
        }
    }
    crate::sfnt::write_sfnt(FLAVOR_TRUETYPE, &tables)
}

fn mac_style(metrics: &FontMetrics) -> u16 {
    let mut style = 0u16;
    if metrics.weight_class >= 700 {
        style |= 0x0001; // bold
    }
    if metrics.italic_angle.abs() > 0.01 {
        style |= 0x0002; // italic
    }
    style
}

pub fn parse_font(bytes: &[u8]) -> Result<Font, FontError> {
    let sfnt = SfntFile::parse(bytes)?;
    sfnt.verify_checksums()?;
    if sfnt.flavor != FLAVOR_TRUETYPE {
        return Err(FontError::Unsupported(
            "only TrueType-flavored fonts are supported",
        ));
    }
    let head_bytes = sfnt.require_table(tag(b"head"))?;
    let hhea_bytes = sfnt.require_table(tag(b"hhea"))?;
    let maxp_bytes = sfnt.require_table(tag(b"maxp"))?;
    let hmtx_bytes = sfnt.require_table(tag(b"hmtx"))?;
    let cmap_bytes = sfnt.require_table(tag(b"cmap"))?;
    let loca_bytes = sfnt.require_table(tag(b"loca"))?;
    let glyf_bytes = sfnt.require_table(tag(b"glyf"))?;
    let name_bytes = sfnt.require_table(tag(b"name"))?;

    let head = HeadTable::parse(head_bytes)?;
    let hhea = HheaTable::parse(hhea_bytes)?;
    let maxp = MaxpTable::parse(maxp_bytes)?;
    let num_glyphs = maxp.num_glyphs as usize;
    let hmtx = Hmtx::parse(hmtx_bytes, num_glyphs, hhea.number_of_hmetrics as usize)?;
    let cmap = Cmap::parse(cmap_bytes)?;
    cmap.validate(num_glyphs)?;
    let loca = parse_loca(loca_bytes, num_glyphs, head.index_to_loc_format == 1)?;
    let raw_glyphs = parse_glyf(glyf_bytes, &loca)?;
    if raw_glyphs.len() != num_glyphs {
        return Err(FontError::Malformed("glyf glyph count does not match maxp"));
    }
    let names = NameTable::parse(name_bytes)?;
    let post = match sfnt.table(tag(b"post")) {
        Some(bytes) => PostTable::parse(bytes, num_glyphs)?,
        None => PostTable {
            italic_angle: 0.0,
            underline_position: 0,
            underline_thickness: 0,
            glyph_names: (0..num_glyphs)
                .map(|index| format!("glyph{index}"))
                .collect(),
        },
    };
    if post.glyph_names.len() != num_glyphs {
        return Err(FontError::Malformed("post glyph count does not match maxp"));
    }

    let point_counts_raw: Vec<usize> = raw_glyphs
        .iter()
        .map(|glyph| glyph.iter().map(Vec::len).sum())
        .collect();
    let mut glyphs = Vec::with_capacity(num_glyphs);
    for (index, points) in raw_glyphs.iter().enumerate() {
        glyphs.push(Glyph::from_font_points(
            post.glyph_names[index].clone(),
            hmtx.advances[index],
            hmtx.left_side_bearings[index],
            points,
        )?);
    }

    let os2_metrics = match sfnt.table(tag(b"OS/2")) {
        Some(bytes) => parse_os2(bytes)?,
        None => Default::default(),
    };
    let metrics = FontMetrics {
        units_per_em: head.units_per_em,
        ascender: hhea.ascender,
        descender: hhea.descender,
        line_gap: hhea.line_gap,
        x_height: os2_metrics
            .x_height
            .unwrap_or((i32::from(head.units_per_em) / 2) as i16),
        cap_height: os2_metrics
            .cap_height
            .unwrap_or((i32::from(head.units_per_em) * 7 / 10) as i16),
        underline_position: post.underline_position,
        underline_thickness: post.underline_thickness,
        revision: head.font_revision,
        weight_class: os2_metrics.weight_class.unwrap_or(400),
        width_class: os2_metrics.width_class.unwrap_or(5),
        italic_angle: post.italic_angle,
    };

    let kerning = match sfnt.table(tag(b"kern")) {
        Some(bytes) => Kerning::parse(bytes)?,
        None => Kerning::new(),
    };
    let gdef = match sfnt.table(tag(b"GDEF")) {
        Some(bytes) => parse_gdef(bytes, num_glyphs)?,
        None => Gdef::default(),
    };
    let gsub = match sfnt.table(tag(b"GSUB")) {
        Some(bytes) => parse_gsub(bytes)?,
        None => Layout::default(),
    };
    let gpos = match sfnt.table(tag(b"GPOS")) {
        Some(bytes) => parse_gpos(bytes)?,
        None => Layout::default(),
    };
    let fvar = match sfnt.table(tag(b"fvar")) {
        Some(bytes) => parse_fvar(bytes, &names)?,
        None => Fvar::default(),
    };
    let gvar = match sfnt.table(tag(b"gvar")) {
        Some(bytes) => {
            if fvar.axes.is_empty() {
                return Err(FontError::Malformed("gvar present without fvar"));
            }
            parse_gvar(bytes, fvar.axes.len(), &point_counts_raw)?
        }
        None => Gvar {
            glyphs: vec![Vec::new(); num_glyphs],
        },
    };

    let has_gvar = !gvar.is_empty();
    let font = Font {
        metrics,
        names,
        glyphs,
        cmap,
        kerning,
        gdef,
        gsub,
        gpos,
        fvar,
        gvar,
    };
    // Canonical TrueType conversion must preserve the point count used by
    // gvar. If it does not (for example an explicit duplicate closing point),
    // reject rather than silently misapplying deltas.
    if has_gvar {
        let canonical = font.point_counts()?;
        if canonical != point_counts_raw {
            return Err(FontError::Unsupported(
                "gvar with non-canonical duplicate contour points",
            ));
        }
    }
    font.validate()?;
    Ok(font)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::{
        Anchor, FeatureRecord, LangSys, Lookup, LookupKind, MarkRecord, ScriptRecord,
        GDEF_CLASS_BASE, GDEF_CLASS_MARK,
    };
    use crate::sfnt::checksum;
    use crate::var::{Axis, Delta, NamedInstance};
    use glyph_geometry::Point;

    fn rectangle(x0: f64, y0: f64, x1: f64, y1: f64) -> Contour {
        let mut contour = Contour::new(Point::new(x0, y0));
        contour.line_to(Point::new(x1, y0));
        contour.line_to(Point::new(x1, y1));
        contour.line_to(Point::new(x0, y1));
        contour.close();
        contour
    }

    pub fn sample_font() -> Font {
        let mut font = Font::new("Glyph Test");
        font.metrics.units_per_em = 1000;
        font.metrics.x_height = 500;
        font.metrics.cap_height = 700;
        let mut a = Glyph::new("A", 600);
        a.left_side_bearing = 20;
        a.contours.push(rectangle(20.0, 0.0, 580.0, 700.0));
        let a_index = font.add_glyph(a);
        font.map('A', a_index);
        let mut b = Glyph::new("B", 550);
        b.left_side_bearing = 30;
        b.contours.push(rectangle(30.0, 0.0, 520.0, 700.0));
        b.contours.push(rectangle(100.0, 300.0, 250.0, 400.0));
        let b_index = font.add_glyph(b);
        font.map('B', b_index);
        let mut space = Glyph::new("space", 250);
        space.left_side_bearing = 0;
        let space_index = font.add_glyph(space);
        font.map(' ', space_index);
        font.kerning.insert(a_index, b_index, -40);
        font
    }

    fn with_layouts(mut font: Font) -> Font {
        let a = font.cmap.lookup('A').expect("A");
        let b = font.cmap.lookup('B').expect("B");
        font.gdef.glyph_classes.insert(a, GDEF_CLASS_BASE);
        font.gdef.glyph_classes.insert(b, GDEF_CLASS_BASE);
        font.gdef.glyph_classes.insert(3, GDEF_CLASS_MARK);
        font.gsub = Layout {
            scripts: vec![ScriptRecord {
                tag: *b"latn",
                default_lang: Some(LangSys {
                    required_feature: None,
                    features: vec![0],
                }),
                languages: Vec::new(),
            }],
            features: vec![FeatureRecord {
                tag: *b"ss01",
                lookups: vec![0],
            }],
            lookups: vec![Lookup {
                flags: 0,
                mark_filtering_set: None,
                kind: LookupKind::SingleSub {
                    coverage: vec![a],
                    substitutes: vec![b],
                },
            }],
        };
        font.gpos = Layout {
            scripts: vec![ScriptRecord {
                tag: *b"latn",
                default_lang: Some(LangSys {
                    required_feature: None,
                    features: vec![0, 1],
                }),
                languages: Vec::new(),
            }],
            features: vec![
                FeatureRecord {
                    tag: *b"kern",
                    lookups: vec![0],
                },
                FeatureRecord {
                    tag: *b"mark",
                    lookups: vec![1],
                },
            ],
            lookups: vec![
                Lookup {
                    flags: 0,
                    mark_filtering_set: None,
                    kind: LookupKind::Pair {
                        coverage: vec![a],
                        pairs: vec![crate::layout::PairEntry {
                            first: a,
                            second: b,
                            value: crate::layout::PairAdjustment {
                                first: crate::layout::ValueRecord::x_advance(-50),
                                second: Default::default(),
                            },
                        }],
                    },
                },
                Lookup {
                    flags: 0,
                    mark_filtering_set: None,
                    kind: LookupKind::MarkBase(crate::layout::MarkBase {
                        mark_coverage: vec![3],
                        base_coverage: vec![a],
                        marks: vec![MarkRecord {
                            class: 0,
                            anchor: Anchor { x: 0, y: 0 },
                        }],
                        bases: vec![crate::layout::BaseRecord {
                            anchors: [(0, Anchor { x: 300, y: 700 })].into_iter().collect(),
                        }],
                    }),
                },
            ],
        };
        font
    }

    fn with_variation(mut font: Font) -> Font {
        let mut axis = Axis::new(*b"wght", 100.0, 400.0, 900.0, "Weight");
        axis.name_id = 256;
        font.fvar.axes.push(axis);
        font.names.set(256, "Weight");
        font.fvar.instances.push(NamedInstance {
            name_id: 257,
            name: "Bold".into(),
            coordinates: vec![700.0],
            flags: 0,
        });
        font.names.set(257, "Bold");
        let mut gvar = Gvar {
            glyphs: vec![Vec::new(); font.glyphs.len()],
        };
        for (index, glyph) in font.glyphs.iter().enumerate() {
            let points = glyph.to_font_points(OUTLINE_TOLERANCE).expect("points");
            let total: usize = points.iter().map(Vec::len).sum();
            let mut deltas = vec![Delta::default(); total + PHANTOM_POINTS];
            for (point_index, delta) in deltas.iter_mut().enumerate().take(total) {
                delta.x = 10 + (point_index % 3) as i16;
                delta.y = 20;
            }
            deltas[total].x = 15; // lsb delta
            deltas[total + 1].x = 65; // pp2: lsb + advance delta
            gvar.glyphs[index].push(crate::var::TupleVariation {
                peak: vec![1.0],
                deltas,
            });
        }
        font.gvar = gvar;
        font
    }

    #[test]
    fn static_font_round_trip() {
        let font = with_layouts(sample_font());
        let bytes = font.to_bytes().expect("write");
        let parsed = Font::parse(&bytes).expect("parse");
        assert_eq!(parsed.glyphs.len(), font.glyphs.len());
        assert_eq!(parsed.cmap, font.cmap);
        assert_eq!(parsed.kerning, font.kerning);
        assert_eq!(parsed.gsub, font.gsub);
        assert_eq!(parsed.gpos, font.gpos);
        assert_eq!(parsed.metrics, font.metrics);
        let again = parsed.to_bytes().expect("rewrite");
        assert_eq!(bytes, again);
    }

    #[test]
    fn variable_font_round_trip_and_metrics() {
        let font = with_variation(sample_font());
        let bytes = font.to_bytes().expect("write");
        let parsed = Font::parse(&bytes).expect("parse");
        assert_eq!(parsed.fvar, font.fvar);
        assert_eq!(parsed.gvar, font.gvar);
        let a = parsed.cmap.lookup('A').expect("A");
        let base = parsed.instance_advance(a, &[(*b"wght", 400.0)]);
        let bold = parsed.instance_advance(a, &[(*b"wght", 900.0)]);
        assert_eq!(base, 600);
        assert_eq!(bold, 650);
        assert_eq!(parsed.instance_lsb(a, &[(*b"wght", 900.0)]), 35);
        let outline = parsed
            .instance_outline(a, &[(*b"wght", 900.0)])
            .expect("outline");
        assert!(!outline.is_empty());
        let again = parsed.to_bytes().expect("rewrite");
        assert_eq!(bytes, again);
    }

    #[test]
    fn axes_without_gvar_are_valid_and_omit_the_table() {
        let mut font = sample_font();
        let mut axis = Axis::new(*b"wght", 100.0, 400.0, 900.0, "Weight");
        axis.name_id = 256;
        font.fvar.axes.push(axis);
        font.names.set(256, "Weight");
        font.gvar = Gvar {
            glyphs: vec![Vec::new(); font.glyphs.len()],
        };
        font.validate().expect("static axes valid");
        let bytes = font.to_bytes().expect("write");
        let sfnt = SfntFile::parse(&bytes).expect("sfnt");
        assert!(sfnt.table(tag(b"fvar")).is_some());
        assert!(sfnt.table(tag(b"gvar")).is_none());
        let parsed = Font::parse(&bytes).expect("parse");
        assert_eq!(parsed.fvar, font.fvar);
        assert!(parsed.gvar.is_empty());
    }

    #[test]
    fn invalid_models_are_rejected_before_writing() {
        let mut font = sample_font();
        font.cmap.insert('Z', 999);
        assert!(font.validate().is_err());
        let mut font = sample_font();
        font.glyphs[2].name = font.glyphs[1].name.clone();
        assert!(font.validate().is_err());
        let mut font = sample_font();
        font.fvar
            .axes
            .push(Axis::new(*b"wght", 900.0, 400.0, 100.0, "Bad"));
        assert!(font.validate().is_err());
        let mut font = sample_font();
        font.gdef.glyph_classes.insert(1, 99);
        assert!(font.validate().is_err());
        let mut font = with_layouts(sample_font());
        font.gpos.lookups[0].flags = crate::layout::LOOKUP_FLAG_USE_MARK_FILTERING_SET;
        font.gpos.lookups[0].mark_filtering_set = Some(99);
        assert!(font.validate().is_err());
    }

    #[test]
    fn repeated_writes_are_deterministic() {
        let font = with_layouts(sample_font());
        let a = font.to_bytes().expect("a");
        let b = font.to_bytes().expect("b");
        assert_eq!(a, b);
        assert_eq!(checksum(&a), checksum(&b));
    }

    #[test]
    fn open_contours_are_rejected() {
        let mut font = sample_font();
        let mut contour = Contour::new(Point::new(0.0, 0.0));
        contour.line_to(Point::new(10.0, 0.0));
        font.glyphs[1].contours.push(contour);
        assert!(font.validate().is_err());
    }

    #[test]
    fn malformed_headers_fail_cleanly() {
        let bytes = with_layouts(sample_font()).to_bytes().expect("write");
        for length in [0, 4, 12, 100, bytes.len() / 2, bytes.len() - 1] {
            assert!(Font::parse(&bytes[..length]).is_err());
        }
    }

    #[test]
    fn missing_required_tables_are_rejected() {
        let mut font = with_layouts(sample_font());
        let bytes = font.to_bytes().expect("write");
        let mut sfnt = SfntFile::parse(&bytes).expect("parse sfnt");
        sfnt.tables.remove(&tag(b"glyf"));
        let broken = sfnt.to_bytes().expect("write sfnt");
        assert!(Font::parse(&broken).is_err());
        font.glyphs.clear();
        assert!(font.validate().is_err());
    }

    #[test]
    fn gvar_without_fvar_is_rejected() {
        let mut font = sample_font();
        font.gvar.glyphs = vec![Vec::new(); font.glyphs.len()];
        font.gvar.glyphs[1].push(crate::var::TupleVariation {
            peak: vec![1.0],
            deltas: vec![Delta::default(); 5],
        });
        assert!(font.validate().is_err());
    }

    #[test]
    fn checksum_corruption_is_detected() {
        let bytes = with_layouts(sample_font()).to_bytes().expect("write");
        let mut broken = bytes.clone();
        // Flip a byte inside the glyf table payload.
        let mid = broken.len() / 2;
        broken[mid] ^= 0xff;
        assert!(Font::parse(&broken).is_err());
    }

    #[test]
    fn metric_tables_are_consistent() {
        let bytes = with_layouts(sample_font()).to_bytes().expect("write");
        let sfnt = SfntFile::parse(&bytes).expect("sfnt");
        let head =
            HeadTable::parse(sfnt.table(tag(b"head")).expect("head")).expect("head parse");
        let hhea =
            HheaTable::parse(sfnt.table(tag(b"hhea")).expect("hhea")).expect("hhea parse");
        assert_eq!(head.units_per_em, 1000);
        assert_eq!(hhea.number_of_hmetrics as usize, 4);
        assert!(head.x_max >= 580);
        assert!(hhea.advance_width_max >= 600);
    }
}
