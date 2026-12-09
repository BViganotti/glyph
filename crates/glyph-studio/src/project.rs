//! The editable Studio project: font state, glyph/contour JSON, layout requests
//! and export. All mutations validate before committing.

use std::collections::BTreeSet;
use std::fmt;

use glyph_font::{Axis, Font, Glyph, Tag, MAX_GLYPHS, MAX_NAME_LENGTH};
use glyph_geometry::error::{MAX_CONTOUR_POINTS, MAX_OUTLINE_CONTOURS};
use glyph_geometry::{Contour, Point, Segment};
use glyph_layout::{layout_text, Alignment, LayoutOptions};
use glyph_shape::{Direction, ShapeOptions};

use crate::demo::demo_font;
use crate::json::Json;

#[derive(Clone, Debug)]
pub struct ApiFailure {
    pub status: u16,
    pub message: String,
}

impl ApiFailure {
    #[must_use]
    pub fn bad_request(message: impl Into<String>) -> Self {
        Self {
            status: 400,
            message: message.into(),
        }
    }

    #[must_use]
    pub fn not_found(message: impl Into<String>) -> Self {
        Self {
            status: 404,
            message: message.into(),
        }
    }

    #[must_use]
    pub fn conflict(message: impl Into<String>) -> Self {
        Self {
            status: 409,
            message: message.into(),
        }
    }

    #[must_use]
    pub fn unprocessable(message: impl Into<String>) -> Self {
        Self {
            status: 422,
            message: message.into(),
        }
    }
}

impl fmt::Display for ApiFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.message)
    }
}

impl std::error::Error for ApiFailure {}

#[derive(Clone)]
pub struct Project {
    pub font: Font,
    pub revision: u64,
    undo: Vec<Font>,
    redo: Vec<Font>,
}

pub const MAX_HISTORY: usize = 40;

impl Project {
    pub fn new() -> Result<Self, ApiFailure> {
        let font = demo_font()
            .map_err(|error| ApiFailure::unprocessable(format!("demo font: {error}")))?;
        Ok(Self {
            font,
            revision: 1,
            undo: Vec::new(),
            redo: Vec::new(),
        })
    }

    fn transaction<T>(
        &mut self,
        action: impl FnOnce(&mut Self) -> Result<T, ApiFailure>,
    ) -> Result<T, ApiFailure> {
        let snapshot = self.font.clone();
        match action(self) {
            Ok(value) => {
                self.undo.push(snapshot);
                if self.undo.len() > MAX_HISTORY {
                    self.undo.remove(0);
                }
                self.redo.clear();
                self.revision = self.revision.saturating_add(1);
                Ok(value)
            }
            Err(error) => {
                self.font = snapshot;
                Err(error)
            }
        }
    }

    pub fn undo(&mut self) -> Result<Json, ApiFailure> {
        let previous = self
            .undo
            .pop()
            .ok_or_else(|| ApiFailure::bad_request("nothing to undo"))?;
        let current = std::mem::replace(&mut self.font, previous);
        self.redo.push(current);
        if self.redo.len() > MAX_HISTORY {
            self.redo.remove(0);
        }
        self.revision = self.revision.saturating_add(1);
        Ok(self.state_json())
    }

    pub fn redo(&mut self) -> Result<Json, ApiFailure> {
        let next = self
            .redo
            .pop()
            .ok_or_else(|| ApiFailure::bad_request("nothing to redo"))?;
        let current = std::mem::replace(&mut self.font, next);
        self.undo.push(current);
        if self.undo.len() > MAX_HISTORY {
            self.undo.remove(0);
        }
        self.revision = self.revision.saturating_add(1);
        Ok(self.state_json())
    }

    pub fn state_json(&self) -> Json {
        let mut glyphs = Vec::with_capacity(self.font.glyphs.len());
        for (index, glyph) in self.font.glyphs.iter().enumerate() {
            let mapped = self
                .font
                .cmap
                .mappings
                .iter()
                .find_map(|(ch, gid)| (*gid as usize == index).then_some(*ch));
            let points = glyph.point_count().unwrap_or(0);
            glyphs.push(Json::object([
                ("gid".into(), Json::number(index as f64)),
                ("name".into(), Json::string(glyph.name.clone())),
                (
                    "char".into(),
                    mapped.map_or(Json::Null, |ch| Json::string(ch.to_string())),
                ),
                (
                    "codepoint".into(),
                    mapped.map_or(Json::Null, |ch| Json::number(ch as u32 as f64)),
                ),
                ("advance".into(), Json::number(f64::from(glyph.advance))),
                (
                    "lsb".into(),
                    Json::number(f64::from(glyph.left_side_bearing)),
                ),
                ("contours".into(), Json::number(glyph.contours.len() as f64)),
                ("points".into(), Json::number(points as f64)),
                (
                    "mark".into(),
                    Json::Bool(self.font.gdef.is_mark(index as u16)),
                ),
            ]));
        }
        let metrics = &self.font.metrics;
        let axes: Vec<Json> = self
            .font
            .fvar
            .axes
            .iter()
            .map(|axis| {
                Json::object([
                    ("tag".into(), Json::string(tag_string(axis.tag))),
                    ("name".into(), Json::string(axis.name.clone())),
                    ("min".into(), number(axis.min)),
                    ("default".into(), number(axis.default)),
                    ("max".into(), number(axis.max)),
                ])
            })
            .collect();
        let instances: Vec<Json> = self
            .font
            .fvar
            .instances
            .iter()
            .map(|instance| {
                let coordinates: Vec<Json> = self
                    .font
                    .fvar
                    .axes
                    .iter()
                    .zip(instance.coordinates.iter())
                    .map(|(axis, value)| {
                        Json::object([
                            ("tag".into(), Json::string(tag_string(axis.tag))),
                            ("value".into(), number(*value)),
                        ])
                    })
                    .collect();
                Json::object([
                    ("name".into(), Json::string(instance.name.clone())),
                    ("coordinates".into(), Json::Array(coordinates)),
                ])
            })
            .collect();
        let mut features = BTreeSet::new();
        for layout in [&self.font.gsub, &self.font.gpos] {
            for feature in &layout.features {
                features.insert(tag_string(feature.tag));
            }
        }
        Json::object([
            ("revision".into(), Json::number(self.revision as f64)),
            ("canUndo".into(), Json::Bool(!self.undo.is_empty())),
            ("canRedo".into(), Json::Bool(!self.redo.is_empty())),
            ("family".into(), Json::string(self.font.names.family())),
            (
                "glyphCount".into(),
                Json::number(self.font.glyphs.len() as f64),
            ),
            (
                "unitsPerEm".into(),
                Json::number(f64::from(metrics.units_per_em)),
            ),
            (
                "metrics".into(),
                Json::object([
                    ("ascender".into(), Json::number(f64::from(metrics.ascender))),
                    (
                        "descender".into(),
                        Json::number(f64::from(metrics.descender)),
                    ),
                    ("lineGap".into(), Json::number(f64::from(metrics.line_gap))),
                    ("xHeight".into(), Json::number(f64::from(metrics.x_height))),
                    (
                        "capHeight".into(),
                        Json::number(f64::from(metrics.cap_height)),
                    ),
                    (
                        "underlinePosition".into(),
                        Json::number(f64::from(metrics.underline_position)),
                    ),
                    (
                        "underlineThickness".into(),
                        Json::number(f64::from(metrics.underline_thickness)),
                    ),
                ]),
            ),
            ("glyphs".into(), Json::Array(glyphs)),
            ("axes".into(), Json::Array(axes)),
            ("instances".into(), Json::Array(instances)),
            (
                "features".into(),
                Json::Array(features.into_iter().map(Json::String).collect()),
            ),
        ])
    }

    pub fn glyph_json(&self, gid: u16) -> Result<Json, ApiFailure> {
        let glyph = self
            .font
            .glyph(gid)
            .ok_or_else(|| ApiFailure::not_found("glyph not found"))?;
        Ok(Json::object([
            ("gid".into(), Json::number(f64::from(gid))),
            ("name".into(), Json::string(glyph.name.clone())),
            ("advance".into(), Json::number(f64::from(glyph.advance))),
            (
                "lsb".into(),
                Json::number(f64::from(glyph.left_side_bearing)),
            ),
            (
                "contours".into(),
                Json::Array(glyph.contours.iter().map(contour_json).collect()),
            ),
        ]))
    }

    pub fn edit_glyph(&mut self, input: &Json) -> Result<Json, ApiFailure> {
        self.transaction(|project| project.edit_glyph_inner(input))
    }

    fn edit_glyph_inner(&mut self, input: &Json) -> Result<Json, ApiFailure> {
        let gid = input
            .get("gid")
            .and_then(Json::as_i64)
            .ok_or_else(|| ApiFailure::bad_request("gid is required"))?;
        if gid < 0 || gid > u16::MAX as i64 {
            return Err(ApiFailure::bad_request("gid is out of range"));
        }
        let gid = gid as u16;
        let contours = parse_contours(
            input
                .get("contours")
                .ok_or_else(|| ApiFailure::bad_request("contours are required"))?,
        )?;
        let advance = input
            .get("advance")
            .and_then(Json::as_i64)
            .unwrap_or_else(|| {
                self.font
                    .glyph(gid)
                    .map_or(500, |glyph| i64::from(glyph.advance))
            });
        if !(0..=65_535).contains(&advance) {
            return Err(ApiFailure::bad_request("advance is out of range"));
        }
        let lsb = input.get("lsb").and_then(Json::as_i64).unwrap_or_else(|| {
            self.font
                .glyph(gid)
                .map_or(0, |glyph| i64::from(glyph.left_side_bearing))
        });
        if !(-32_768..=32_767).contains(&lsb) {
            return Err(ApiFailure::bad_request("lsb is out of range"));
        }
        let old = self
            .font
            .glyph(gid)
            .cloned()
            .ok_or_else(|| ApiFailure::not_found("glyph not found"))?;
        let mut glyph = Glyph::new(old.name.clone(), advance as u16);
        glyph.left_side_bearing = lsb as i16;
        glyph.contours = contours;
        glyph.validate(gid as usize).map_err(|error| {
            ApiFailure::bad_request(format!("glyph is invalid: {error}"))
        })?;
        let before_points = old.point_count().unwrap_or(0);
        let after_points = glyph.point_count().unwrap_or(0);
        self.font.glyphs[gid as usize] = glyph;
        // Structural edits change the variation point count. Rather than
        // misapply stale deltas, drop this glyph's variation masters and tell
        // the client through the standard state event.
        if before_points != after_points {
            if let Some(tuples) = self.font.gvar.glyphs.get_mut(gid as usize) {
                tuples.clear();
            }
        }
        self.font.validate().map_err(|error| {
            ApiFailure::unprocessable(format!("font is invalid: {error}"))
        })?;
        self.glyph_json(gid)
    }

    pub fn add_glyph(&mut self, input: &Json) -> Result<Json, ApiFailure> {
        self.transaction(|project| project.add_glyph_inner(input))
    }

    fn add_glyph_inner(&mut self, input: &Json) -> Result<Json, ApiFailure> {
        let ch = input
            .get("char")
            .and_then(Json::as_str)
            .ok_or_else(|| ApiFailure::bad_request("char is required"))?;
        let mut chars = ch.chars();
        let ch = chars
            .next()
            .ok_or_else(|| ApiFailure::bad_request("char must not be empty"))?;
        if chars.next().is_some() {
            return Err(ApiFailure::bad_request(
                "char must be exactly one code point",
            ));
        }
        if self.font.cmap.lookup(ch).is_some() {
            return Err(ApiFailure::conflict("character is already mapped"));
        }
        if self.font.glyphs.len() >= MAX_GLYPHS {
            return Err(ApiFailure::conflict("font glyph limit reached"));
        }
        let requested_name = input.get("name").and_then(Json::as_str).map(str::to_string);
        let mut name = requested_name.unwrap_or_else(|| format!("uni{:04X}", ch as u32));
        if name.is_empty() || name.len() > MAX_NAME_LENGTH || !name.is_ascii() {
            return Err(ApiFailure::bad_request("glyph name is invalid"));
        }
        if self.font.glyphs.iter().any(|glyph| glyph.name == name) {
            name = format!("uni{:04X}-{}", ch as u32, self.font.glyphs.len());
        }
        let advance = 500u16;
        let glyph = Glyph::new(name, advance);
        let gid = self.font.add_glyph(glyph);
        self.font.map(ch, gid);
        if !self.font.fvar.axes.is_empty() {
            while self.font.gvar.glyphs.len() < self.font.glyphs.len() {
                self.font.gvar.glyphs.push(Vec::new());
            }
        }
        self.font.validate().map_err(|error| {
            ApiFailure::unprocessable(format!("font is invalid: {error}"))
        })?;
        self.glyph_json(gid)
    }

    pub fn update_metrics(&mut self, input: &Json) -> Result<Json, ApiFailure> {
        self.transaction(|project| project.update_metrics_inner(input))?;
        Ok(self.state_json())
    }

    fn update_metrics_inner(&mut self, input: &Json) -> Result<(), ApiFailure> {
        let mut metrics = self.font.metrics;
        if let Some(value) = input.get("unitsPerEm").and_then(Json::as_i64) {
            if !(16..=16_384).contains(&value) {
                return Err(ApiFailure::bad_request("unitsPerEm must be 16..16384"));
            }
            metrics.units_per_em = value as u16;
        }
        if let Some(value) = input.get("ascender").and_then(Json::as_i64) {
            metrics.ascender = value
                .try_into()
                .map_err(|_| ApiFailure::bad_request("ascender is out of range"))?;
        }
        if let Some(value) = input.get("descender").and_then(Json::as_i64) {
            metrics.descender = value
                .try_into()
                .map_err(|_| ApiFailure::bad_request("descender is out of range"))?;
        }
        if let Some(value) = input.get("lineGap").and_then(Json::as_i64) {
            metrics.line_gap = value
                .try_into()
                .map_err(|_| ApiFailure::bad_request("lineGap is out of range"))?;
        }
        if let Some(value) = input.get("xHeight").and_then(Json::as_i64) {
            metrics.x_height = value
                .try_into()
                .map_err(|_| ApiFailure::bad_request("xHeight is out of range"))?;
        }
        if let Some(value) = input.get("capHeight").and_then(Json::as_i64) {
            metrics.cap_height = value
                .try_into()
                .map_err(|_| ApiFailure::bad_request("capHeight is out of range"))?;
        }
        metrics.validate().map_err(|error| {
            ApiFailure::bad_request(format!("metrics are invalid: {error}"))
        })?;
        self.font.metrics = metrics;
        self.font.validate().map_err(|error| {
            ApiFailure::unprocessable(format!("font is invalid: {error}"))
        })?;
        Ok(())
    }

    pub fn update_axis(&mut self, input: &Json) -> Result<Json, ApiFailure> {
        self.transaction(|project| project.update_axis_inner(input))?;
        Ok(self.state_json())
    }

    fn update_axis_inner(&mut self, input: &Json) -> Result<(), ApiFailure> {
        let tag = input
            .get("tag")
            .and_then(Json::as_str)
            .and_then(parse_tag)
            .ok_or_else(|| ApiFailure::bad_request("a four-byte axis tag is required"))?;
        let index = self
            .font
            .fvar
            .axes
            .iter()
            .position(|axis| axis.tag == tag)
            .ok_or_else(|| ApiFailure::not_found("axis not found"))?;
        let current = self.font.fvar.axes[index].clone();
        let min = optional_number(input, "min").unwrap_or(current.min);
        let default = optional_number(input, "default").unwrap_or(current.default);
        let max = optional_number(input, "max").unwrap_or(current.max);
        let name = input
            .get("name")
            .and_then(Json::as_str)
            .map(str::to_string)
            .unwrap_or(current.name);
        if name.is_empty() || name.len() > MAX_NAME_LENGTH {
            return Err(ApiFailure::bad_request("axis name is invalid"));
        }
        let axis = Axis {
            tag,
            min,
            default,
            max,
            flags: current.flags,
            name_id: current.name_id,
            name: name.clone(),
        };
        axis.validate().map_err(|error| {
            ApiFailure::bad_request(format!("axis is invalid: {error}"))
        })?;
        self.font.fvar.axes[index] = axis;
        if let Some(axis_name) = self.font.fvar.axes.get(index).map(|axis| axis.name_id) {
            self.font.names.set(axis_name, name);
        }
        for instance in &self.font.fvar.instances {
            if instance.coordinates.len() == self.font.fvar.axes.len() {
                for (value, axis) in
                    instance.coordinates.iter().zip(self.font.fvar.axes.iter())
                {
                    if *value < axis.min || *value > axis.max {
                        return Err(ApiFailure::conflict(
                            "a named instance falls outside the new axis range",
                        ));
                    }
                }
            }
        }
        self.font.validate().map_err(|error| {
            ApiFailure::unprocessable(format!("font is invalid: {error}"))
        })?;
        Ok(())
    }

    pub fn shape_json(&self, input: &Json) -> Result<Json, ApiFailure> {
        let text = input
            .get("text")
            .and_then(Json::as_str)
            .ok_or_else(|| ApiFailure::bad_request("text is required"))?;
        if text.len() > 100_000 {
            return Err(ApiFailure::bad_request("text is too long"));
        }
        let size = optional_number(input, "size").unwrap_or(32.0);
        let width = optional_number(input, "width").unwrap_or(760.0);
        let line_height = optional_number(input, "lineHeight").unwrap_or(1.2);
        let align = match input.get("align").and_then(Json::as_str).unwrap_or("left") {
            "left" => Alignment::Left,
            "center" => Alignment::Center,
            "right" => Alignment::Right,
            "justify" => Alignment::Justify,
            other => {
                return Err(ApiFailure::bad_request(format!(
                    "unknown alignment '{other}'"
                )))
            }
        };
        let mut shape = ShapeOptions::default();
        if let Some(features) = input.get("features").and_then(Json::as_array) {
            if features.len() > 32 {
                return Err(ApiFailure::bad_request("too many feature tags"));
            }
            for feature in features {
                let tag = feature.as_str().and_then(parse_tag).ok_or_else(|| {
                    ApiFailure::bad_request("feature tags must be four ASCII characters")
                })?;
                shape.features.push(tag);
            }
        }
        if let Some(disabled) = input.get("disabledFeatures").and_then(Json::as_array) {
            if disabled.len() > 32 {
                return Err(ApiFailure::bad_request("too many disabled feature tags"));
            }
            for feature in disabled {
                let tag = feature.as_str().and_then(parse_tag).ok_or_else(|| {
                    ApiFailure::bad_request("feature tags must be four ASCII characters")
                })?;
                shape.disabled_features.push(tag);
            }
        }
        if let Some(variations) = input.get("variations").and_then(Json::as_object) {
            if variations.len() > 16 {
                return Err(ApiFailure::bad_request("too many variations"));
            }
            for (tag, value) in variations {
                let tag = parse_tag(tag).ok_or_else(|| {
                    ApiFailure::bad_request("variation tags must be four ASCII characters")
                })?;
                if self.font.fvar.axis(tag).is_none() {
                    return Err(ApiFailure::bad_request(format!(
                        "unknown axis '{}'",
                        String::from_utf8_lossy(&tag)
                    )));
                }
                let value = value.as_f64().ok_or_else(|| {
                    ApiFailure::bad_request("variation values must be numbers")
                })?;
                if !value.is_finite() {
                    return Err(ApiFailure::bad_request("variation values must be finite"));
                }
                shape.variations.push((tag, value));
            }
        }
        if input.get("rtl").and_then(Json::as_bool).unwrap_or(false) {
            shape.direction = Direction::RightToLeft;
        }
        let variations = shape.variations.clone();
        let options = LayoutOptions {
            max_width: width,
            font_size: size,
            line_height,
            align,
            shape,
            max_lines: 2_000,
        };
        let layout = layout_text(&self.font, text, &options)
            .map_err(|error| ApiFailure::bad_request(format!("layout failed: {error}")))?;
        let mut unique_gids = BTreeSet::new();
        for line in &layout.lines {
            for glyph in &line.glyphs {
                unique_gids.insert(glyph.glyph_id);
            }
        }
        if unique_gids.len() > 512 {
            return Err(ApiFailure::bad_request(
                "text uses too many distinct glyphs for the inspector",
            ));
        }
        let mut outlines = std::collections::BTreeMap::new();
        for gid in unique_gids {
            let contours =
                self.font
                    .instance_outline(gid, &variations)
                    .map_err(|error| {
                        ApiFailure::unprocessable(format!("outline failed: {error}"))
                    })?;
            let advance = self.font.instance_advance(gid, &variations);
            let contour_json: Vec<Json> = contours.iter().map(contour_json).collect();
            outlines.insert(
                gid.to_string(),
                Json::object([
                    ("gid".into(), Json::number(f64::from(gid))),
                    ("advance".into(), Json::number(f64::from(advance))),
                    ("contours".into(), Json::Array(contour_json)),
                ]),
            );
        }
        let lines: Vec<Json> = layout
            .lines
            .iter()
            .map(|line| {
                let glyphs: Vec<Json> = line
                    .glyphs
                    .iter()
                    .map(|glyph| {
                        Json::object([
                            ("gid".into(), Json::number(f64::from(glyph.glyph_id))),
                            ("cluster".into(), Json::number(f64::from(glyph.cluster))),
                            ("x".into(), number3(glyph.x)),
                            ("y".into(), number3(glyph.y)),
                            ("advance".into(), number3(glyph.advance)),
                            ("xOffset".into(), number3(glyph.x_offset)),
                            ("yOffset".into(), number3(glyph.y_offset)),
                        ])
                    })
                    .collect();
                Json::object([
                    ("index".into(), Json::number(line.index as f64)),
                    ("start".into(), Json::number(line.start as f64)),
                    ("end".into(), Json::number(line.end as f64)),
                    ("text".into(), Json::string(line.text.clone())),
                    ("width".into(), number3(line.width)),
                    ("baseline".into(), number3(line.baseline)),
                    ("hardBreak".into(), Json::Bool(line.hard_break)),
                    ("glyphs".into(), Json::Array(glyphs)),
                ])
            })
            .collect();
        Ok(Json::object([
            ("script".into(), Json::string(tag_string(layout.script))),
            (
                "direction".into(),
                Json::string(if layout.direction == Direction::RightToLeft {
                    "rtl"
                } else {
                    "ltr"
                }),
            ),
            (
                "glyphCount".into(),
                Json::number(layout.glyph_count() as f64),
            ),
            ("contentWidth".into(), number3(layout.content_width)),
            ("height".into(), number3(layout.height)),
            ("lineHeight".into(), number3(layout.line_height_px)),
            ("lines".into(), Json::Array(lines)),
            ("outlines".into(), Json::Object(outlines)),
        ]))
    }

    pub fn export(&self) -> Result<Vec<u8>, ApiFailure> {
        self.font
            .to_bytes()
            .map_err(|error| ApiFailure::unprocessable(format!("export failed: {error}")))
    }
}

fn contour_json(contour: &Contour) -> Json {
    let segments: Vec<Json> = contour
        .segments
        .iter()
        .map(|segment| match segment {
            Segment::Line { to } => Json::object([
                ("type".into(), Json::string("line")),
                ("to".into(), point_json(*to)),
            ]),
            Segment::Quad { control, to } => Json::object([
                ("type".into(), Json::string("quad")),
                ("control".into(), point_json(*control)),
                ("to".into(), point_json(*to)),
            ]),
            Segment::Cubic { c1, c2, to } => Json::object([
                ("type".into(), Json::string("cubic")),
                ("c1".into(), point_json(*c1)),
                ("c2".into(), point_json(*c2)),
                ("to".into(), point_json(*to)),
            ]),
        })
        .collect();
    Json::object([
        ("start".into(), point_json(contour.start)),
        ("closed".into(), Json::Bool(contour.closed)),
        ("segments".into(), Json::Array(segments)),
    ])
}

fn point_json(point: Point) -> Json {
    Json::Array(vec![number3(point.x), number3(point.y)])
}

fn parse_contours(value: &Json) -> Result<Vec<Contour>, ApiFailure> {
    let array = value
        .as_array()
        .ok_or_else(|| ApiFailure::bad_request("contours must be an array"))?;
    if array.len() > MAX_OUTLINE_CONTOURS {
        return Err(ApiFailure::bad_request("too many contours"));
    }
    let mut contours = Vec::with_capacity(array.len());
    let mut total_points = 0usize;
    for value in array {
        let object = value
            .as_object()
            .ok_or_else(|| ApiFailure::bad_request("contour must be an object"))?;
        let start = parse_point(
            object
                .get("start")
                .ok_or_else(|| ApiFailure::bad_request("contour start is required"))?,
        )?;
        if object.get("closed").and_then(Json::as_bool) == Some(false) {
            return Err(ApiFailure::bad_request("open contours cannot be saved"));
        }
        let segments = object
            .get("segments")
            .and_then(Json::as_array)
            .ok_or_else(|| ApiFailure::bad_request("contour segments are required"))?;
        if segments.len() > MAX_CONTOUR_POINTS {
            return Err(ApiFailure::bad_request("too many contour segments"));
        }
        if segments.is_empty() {
            return Err(ApiFailure::bad_request("contour must have segments"));
        }
        let mut contour = Contour::new(start);
        for segment in segments {
            let segment = segment
                .as_object()
                .ok_or_else(|| ApiFailure::bad_request("segment must be an object"))?;
            let kind = segment
                .get("type")
                .and_then(Json::as_str)
                .ok_or_else(|| ApiFailure::bad_request("segment type is required"))?;
            match kind {
                "line" => {
                    let to = parse_point(required(segment, "to")?)?;
                    contour.line_to(to);
                    total_points += 1;
                }
                "quad" => {
                    let control = parse_point(required(segment, "control")?)?;
                    let to = parse_point(required(segment, "to")?)?;
                    contour.quad_to(control, to);
                    total_points += 2;
                }
                "cubic" => {
                    let c1 = parse_point(required(segment, "c1")?)?;
                    let c2 = parse_point(required(segment, "c2")?)?;
                    let to = parse_point(required(segment, "to")?)?;
                    contour.cubic_to(c1, c2, to);
                    total_points += 3;
                }
                _ => return Err(ApiFailure::bad_request("unknown segment type")),
            }
            if total_points > MAX_CONTOUR_POINTS {
                return Err(ApiFailure::bad_request("too many contour points"));
            }
        }
        contour.close();
        contour.validate().map_err(|error| {
            ApiFailure::bad_request(format!("contour is invalid: {error}"))
        })?;
        contours.push(contour);
    }
    Ok(contours)
}

fn required<'a>(
    object: &'a std::collections::BTreeMap<String, Json>,
    key: &str,
) -> Result<&'a Json, ApiFailure> {
    object
        .get(key)
        .ok_or_else(|| ApiFailure::bad_request(format!("segment is missing '{key}'")))
}

fn parse_point(value: &Json) -> Result<Point, ApiFailure> {
    let array = value
        .as_array()
        .ok_or_else(|| ApiFailure::bad_request("point must be [x, y]"))?;
    if array.len() != 2 {
        return Err(ApiFailure::bad_request(
            "point must have exactly two coordinates",
        ));
    }
    let x = array[0]
        .as_f64()
        .ok_or_else(|| ApiFailure::bad_request("point x must be a number"))?;
    let y = array[1]
        .as_f64()
        .ok_or_else(|| ApiFailure::bad_request("point y must be a number"))?;
    if !x.is_finite() || !y.is_finite() {
        return Err(ApiFailure::bad_request("point coordinates must be finite"));
    }
    if x.abs() > 32_767.0 || y.abs() > 32_767.0 {
        return Err(ApiFailure::bad_request(
            "point coordinates are out of range",
        ));
    }
    Ok(Point::new(x, y))
}

fn optional_number(input: &Json, key: &str) -> Option<f64> {
    input.get(key).and_then(Json::as_f64)
}

pub fn parse_tag(text: &str) -> Option<Tag> {
    let bytes = text.as_bytes();
    (bytes.len() == 4 && bytes.iter().all(|byte| byte.is_ascii_graphic())).then(|| {
        let mut tag = [b' '; 4];
        tag.copy_from_slice(bytes);
        tag
    })
}

fn tag_string(tag: Tag) -> String {
    tag.iter().map(|byte| char::from(*byte)).collect()
}

fn number(value: f64) -> Json {
    Json::Number(value)
}

fn number3(value: f64) -> Json {
    Json::Number((value * 1000.0).round() / 1000.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn project_builds_and_serializes_state() {
        let project = Project::new().expect("project");
        let state = project.state_json();
        assert_eq!(
            state.get("glyphCount").and_then(Json::as_i64),
            Some(project.font.glyphs.len() as i64)
        );
        assert!(state.get("glyphs").and_then(Json::as_array).is_some());
        assert!(state.get("axes").and_then(Json::as_array).is_some());
        let bytes = state.to_string().expect("json");
        assert!(bytes.contains("Glyph Sans"));
    }

    #[test]
    fn glyph_edit_round_trips_and_bumps_revision() {
        let mut project = Project::new().expect("project");
        let gid = project.font.cmap.lookup('A').expect("A");
        let original = project.glyph_json(gid).expect("glyph");
        let revision = project.revision;
        let updated = project.edit_glyph(&original).expect("edit");
        assert_eq!(updated.get("name").and_then(Json::as_str), Some("A"));
        assert_eq!(project.revision, revision + 1);
    }

    #[test]
    fn structural_edit_drops_stale_variation_masters() {
        let mut project = Project::new().expect("project");
        let gid = project.font.cmap.lookup('A').expect("A");
        assert!(!project.font.gvar.glyphs[gid as usize].is_empty());
        let glyph = project.glyph_json(gid).expect("glyph");
        let mut contours = glyph
            .get("contours")
            .and_then(Json::as_array)
            .expect("contours")
            .to_vec();
        contours.push(Json::object([
            (
                "start".into(),
                Json::Array(vec![Json::number(10.0), Json::number(10.0)]),
            ),
            ("closed".into(), Json::Bool(true)),
            (
                "segments".into(),
                Json::Array(vec![Json::object([
                    ("type".into(), Json::string("line")),
                    (
                        "to".into(),
                        Json::Array(vec![Json::number(20.0), Json::number(20.0)]),
                    ),
                ])]),
            ),
        ]));
        let mut object = glyph.as_object().expect("object").clone();
        object.insert("contours".into(), Json::Array(contours));
        project
            .edit_glyph(&Json::Object(object))
            .expect("edit with extra contour");
        assert!(project.font.gvar.glyphs[gid as usize].is_empty());
        project.export().expect("export after structural edit");
    }

    #[test]
    fn metrics_and_axis_edits_validate() {
        let mut project = Project::new().expect("project");
        let metrics = Json::object([("ascender".into(), Json::number(760))]);
        project.update_metrics(&metrics).expect("metrics");
        assert_eq!(project.font.metrics.ascender, 760);
        let bad = Json::object([("descender".into(), Json::number(2000))]);
        assert!(project.update_metrics(&bad).is_err());
        let axis = Json::object([
            ("tag".into(), Json::string("wght")),
            ("max".into(), Json::number(1000)),
        ]);
        project.update_axis(&axis).expect("axis");
        assert_eq!(project.font.fvar.axis(*b"wght").expect("axis").max, 1000.0);
    }

    #[test]
    fn add_glyph_maps_a_new_code_point() {
        let mut project = Project::new().expect("project");
        let before = project.font.glyphs.len();
        let input = Json::object([("char".into(), Json::string("Ж"))]);
        let result = project.add_glyph(&input).expect("add glyph");
        assert_eq!(project.font.glyphs.len(), before + 1);
        assert!(result.get("name").and_then(Json::as_str).is_some());
        assert!(project.add_glyph(&input).is_err());
    }

    #[test]
    fn shaping_endpoint_returns_positioned_lines() {
        let project = Project::new().expect("project");
        let request = Json::object([
            ("text".into(), Json::string("To fi")),
            ("size".into(), Json::number(32)),
            ("width".into(), Json::number(400)),
            ("features".into(), Json::Array(vec![Json::string("liga")])),
            (
                "variations".into(),
                Json::object([("wght".into(), Json::number(700))]),
            ),
        ]);
        let result = project.shape_json(&request).expect("shape");
        assert!(result.get("lines").and_then(Json::as_array).is_some());
        assert!(result.get("glyphCount").and_then(Json::as_i64).unwrap_or(0) > 0);
        assert!(!result
            .get("outlines")
            .and_then(Json::as_object)
            .expect("outlines")
            .is_empty());
    }

    #[test]
    fn undo_redo_and_failed_edits_are_transactional() {
        let mut project = Project::new().expect("project");
        let original_ascender = project.font.metrics.ascender;
        let metrics = Json::object([("ascender".into(), Json::number(760))]);
        project.update_metrics(&metrics).expect("metrics");
        assert_eq!(project.font.metrics.ascender, 760);
        assert!(project.state_json().get("canUndo").and_then(Json::as_bool) == Some(true));
        let undo = project.undo().expect("undo");
        assert_eq!(project.font.metrics.ascender, original_ascender);
        assert_eq!(undo.get("canRedo").and_then(Json::as_bool), Some(true));
        project.redo().expect("redo");
        assert_eq!(project.font.metrics.ascender, 760);

        let revision = project.revision;
        let before = project.font.metrics;
        let invalid = Json::object([("descender".into(), Json::number(9000))]);
        assert!(project.update_metrics(&invalid).is_err());
        assert_eq!(project.font.metrics, before);
        assert_eq!(project.revision, revision);
        assert_eq!(project.font.glyphs.len(), project.font.glyphs.len());
    }

    #[test]
    fn history_is_bounded() {
        let mut project = Project::new().expect("project");
        for index in 0..(MAX_HISTORY + 8) {
            let metrics = Json::object([(
                "ascender".into(),
                Json::number((700 + (index % 50)) as f64),
            )]);
            project.update_metrics(&metrics).expect("metrics");
        }
        assert_eq!(project.undo.len(), MAX_HISTORY);
        let mut undos = 0;
        while project.undo().is_ok() {
            undos += 1;
        }
        assert_eq!(undos, MAX_HISTORY);
        assert!(project.undo().is_err());
    }

    #[test]
    fn failed_axis_edit_rolls_back_every_field() {
        let mut project = Project::new().expect("project");
        let before = project.font.fvar.clone();
        let revision = project.revision;
        let invalid = Json::object([
            ("tag".into(), Json::string("wght")),
            ("max".into(), Json::number(50)),
        ]);
        assert!(project.update_axis(&invalid).is_err());
        assert_eq!(project.font.fvar, before);
        assert_eq!(project.revision, revision);
        let state = project.state_json();
        assert_eq!(
            state.get("revision").and_then(Json::as_i64),
            Some(revision as i64)
        );
    }

    #[test]
    fn duplicate_glyph_names_and_out_of_range_glyphs_are_rejected() {
        let mut project = Project::new().expect("project");
        let gid = project.font.cmap.lookup('A').expect("A");
        let mut glyph = project.glyph_json(gid).expect("glyph");
        let mut object = glyph.as_object().expect("object").clone();
        // Add a contour with invalid coordinates to force a rollback.
        object.insert(
            "contours".into(),
            Json::Array(vec![Json::object([
                (
                    "start".into(),
                    Json::Array(vec![Json::number(1e20), Json::number(0.0)]),
                ),
                ("closed".into(), Json::Bool(true)),
                (
                    "segments".into(),
                    Json::Array(vec![Json::object([
                        ("type".into(), Json::string("line")),
                        (
                            "to".into(),
                            Json::Array(vec![Json::number(2.0), Json::number(0.0)]),
                        ),
                    ])]),
                ),
            ])]),
        );
        glyph = Json::Object(object);
        assert!(project.edit_glyph(&glyph).is_err());
        assert!(project.glyph_json(9999).is_err());

        let mut names_font = project.font.clone();
        names_font.glyphs[2].name = names_font.glyphs[1].name.clone();
        assert!(names_font.validate().is_err());
    }

    #[test]
    fn export_after_a_full_edit_sequence_is_valid() {
        let mut project = Project::new().expect("project");
        let gid = project.font.cmap.lookup('B').expect("B");
        let mut glyph = project.glyph_json(gid).expect("glyph");
        let mut object = glyph.as_object().expect("object").clone();
        object.insert("advance".into(), Json::number(777));
        glyph = Json::Object(object);
        project.edit_glyph(&glyph).expect("edit");
        project
            .update_metrics(&Json::object([
                ("ascender".into(), Json::number(820)),
                ("descender".into(), Json::number(-180)),
            ]))
            .expect("metrics");
        project
            .add_glyph(&Json::object([("char".into(), Json::string("Ж"))]))
            .expect("new glyph");
        project
            .update_axis(&Json::object([
                ("tag".into(), Json::string("wdth")),
                ("max".into(), Json::number(130)),
            ]))
            .expect("axis");
        project.undo().expect("undo axis");
        project.undo().expect("undo glyph");
        project.redo().expect("redo glyph");
        let bytes = project.export().expect("export");
        let parsed = Font::parse(&bytes).expect("parse export");
        assert_eq!(parsed.glyphs.len(), project.font.glyphs.len());
        assert_eq!(parsed.glyphs[gid as usize].advance, 777);
        assert_eq!(parsed.metrics.ascender, 820);
        parsed.validate().expect("export validates");
    }

    #[test]
    fn invalid_geometry_is_rejected() {
        let mut project = Project::new().expect("project");
        let gid = project.font.cmap.lookup('A').expect("A");
        let mut glyph = project.glyph_json(gid).expect("glyph");
        let object = glyph.as_object().expect("object").clone();
        let mut contours = object
            .get("contours")
            .and_then(Json::as_array)
            .expect("contours")
            .to_vec();
        contours[0] = Json::object([
            (
                "start".into(),
                Json::Array(vec![Json::number(0.0), Json::number(0.0)]),
            ),
            ("closed".into(), Json::Bool(false)),
            (
                "segments".into(),
                Json::Array(vec![Json::object([
                    ("type".into(), Json::string("line")),
                    (
                        "to".into(),
                        Json::Array(vec![Json::number(10.0), Json::number(10.0)]),
                    ),
                ])]),
            ),
        ]);
        let mut changed = object;
        changed.insert("contours".into(), Json::Array(contours));
        glyph = Json::Object(changed);
        assert!(project.edit_glyph(&glyph).is_err());
    }
}
