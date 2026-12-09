//! The authored Glyph Sans demo font: variable outlines, kerning, ligatures and
//! mark attachment. No external font data is used.

pub mod glyphs;

use std::collections::BTreeMap;

use glyph_font::{
    Anchor, Axis, BaseRecord, ClassDef, FeatureRecord, Font, FontError, Fvar, Gdef, Glyph,
    Gvar, LangSys, Layout, Ligature, Lookup, LookupKind, MarkBase, MarkRecord,
    NamedInstance, PairAdjustment, PairEntry, ScriptRecord, TupleVariation, ValueRecord,
    GDEF_CLASS_BASE, GDEF_CLASS_LIGATURE, GDEF_CLASS_MARK, LOOKUP_FLAG_IGNORE_MARKS,
    PHANTOM_POINTS,
};
use glyph_geometry::error::MAX_CONTOUR_POINTS;
use glyph_geometry::{Contour, FontPoint, Point};

use glyphs::Skeleton;

const AXIS_WEIGHT: [u8; 4] = *b"wght";
const AXIS_WIDTH: [u8; 4] = *b"wdth";
const AXIS_SLANT: [u8; 4] = *b"slnt";

#[derive(Clone, Copy, Debug)]
struct Params {
    weight: f64,
    width: f64,
    slant: f64,
}

impl Default for Params {
    fn default() -> Self {
        Self {
            weight: 400.0,
            width: 100.0,
            slant: 0.0,
        }
    }
}

struct Definition {
    name: &'static str,
    ch: Option<char>,
    skeleton: Skeleton,
}

const ASCII: &[(char, &str)] = &[
    ('!', "exclam"),
    ('"', "quotedbl"),
    ('#', "numbersign"),
    ('$', "dollar"),
    ('%', "percent"),
    ('&', "ampersand"),
    ('\'', "quotesingle"),
    ('(', "parenleft"),
    (')', "parenright"),
    ('*', "asterisk"),
    ('+', "plus"),
    (',', "comma"),
    ('-', "hyphen"),
    ('.', "period"),
    ('/', "slash"),
    ('0', "zero"),
    ('1', "one"),
    ('2', "two"),
    ('3', "three"),
    ('4', "four"),
    ('5', "five"),
    ('6', "six"),
    ('7', "seven"),
    ('8', "eight"),
    ('9', "nine"),
    (':', "colon"),
    (';', "semicolon"),
    ('<', "less"),
    ('=', "equal"),
    ('>', "greater"),
    ('?', "question"),
    ('@', "at"),
    ('A', "A"),
    ('B', "B"),
    ('C', "C"),
    ('D', "D"),
    ('E', "E"),
    ('F', "F"),
    ('G', "G"),
    ('H', "H"),
    ('I', "I"),
    ('J', "J"),
    ('K', "K"),
    ('L', "L"),
    ('M', "M"),
    ('N', "N"),
    ('O', "O"),
    ('P', "P"),
    ('Q', "Q"),
    ('R', "R"),
    ('S', "S"),
    ('T', "T"),
    ('U', "U"),
    ('V', "V"),
    ('W', "W"),
    ('X', "X"),
    ('Y', "Y"),
    ('Z', "Z"),
    ('[', "bracketleft"),
    ('\\', "backslash"),
    (']', "bracketright"),
    ('^', "asciicircum"),
    ('_', "underscore"),
    ('`', "grave"),
    ('a', "a"),
    ('b', "b"),
    ('c', "c"),
    ('d', "d"),
    ('e', "e"),
    ('f', "f"),
    ('g', "g"),
    ('h', "h"),
    ('i', "i"),
    ('j', "j"),
    ('k', "k"),
    ('l', "l"),
    ('m', "m"),
    ('n', "n"),
    ('o', "o"),
    ('p', "p"),
    ('q', "q"),
    ('r', "r"),
    ('s', "s"),
    ('t', "t"),
    ('u', "u"),
    ('v', "v"),
    ('w', "w"),
    ('x', "x"),
    ('y', "y"),
    ('z', "z"),
    ('{', "braceleft"),
    ('|', "bar"),
    ('}', "braceright"),
    ('~', "asciitilde"),
];

#[must_use]
pub fn demo_font() -> Result<Font, FontError> {
    let mut font = Font::new("Glyph Sans");
    font.metrics.units_per_em = 1000;
    font.metrics.ascender = 800;
    font.metrics.descender = -200;
    font.metrics.line_gap = 0;
    font.metrics.x_height = 500;
    font.metrics.cap_height = 700;
    font.metrics.underline_position = -110;
    font.metrics.underline_thickness = 55;
    font.metrics.revision = 0x0001_0000;
    font.metrics.weight_class = 400;
    font.metrics.width_class = 5;
    font.names.set(3, "Glyph Sans Regular 1.000");
    font.names.set(4, "Glyph Sans Regular");
    font.names.set(5, "Version 1.000");
    font.names.set(6, "GlyphSans-Regular");
    font.names.set(16, "Glyph Sans");
    font.names.set(17, "Regular");
    // `Font::new` seeds an empty .notdef; the demo authors its own below.
    font.glyphs.clear();

    let mut definitions = Vec::new();
    definitions.push(Definition {
        name: ".notdef",
        ch: None,
        skeleton: glyphs::skeleton(".notdef").ok_or(FontError::Malformed("demo notdef"))?,
    });
    definitions.push(Definition {
        name: "space",
        ch: Some(' '),
        skeleton: glyphs::skeleton("space").ok_or(FontError::Malformed("demo space"))?,
    });
    for (ch, name) in ASCII {
        if let Some(skeleton) = glyphs::skeleton(name) {
            definitions.push(Definition {
                name,
                ch: Some(*ch),
                skeleton,
            });
        }
    }
    definitions.push(Definition {
        name: "acutecomb",
        ch: Some('\u{0301}'),
        skeleton: glyphs::skeleton("acutecomb").ok_or(FontError::Malformed("demo mark"))?,
    });
    definitions.push(Definition {
        name: "fi",
        ch: None,
        skeleton: glyphs::ligature_skeleton("f", "i")
            .ok_or(FontError::Malformed("demo fi"))?,
    });
    definitions.push(Definition {
        name: "fl",
        ch: None,
        skeleton: glyphs::ligature_skeleton("f", "l")
            .ok_or(FontError::Malformed("demo fl"))?,
    });
    definitions.push(Definition {
        name: "g.alt",
        ch: None,
        skeleton: glyphs::alternate_g_skeleton(),
    });
    if definitions.len() > glyph_font::error::MAX_GLYPHS {
        return Err(FontError::LimitExceeded {
            what: "demo glyphs",
            limit: glyph_font::error::MAX_GLYPHS,
        });
    }

    let params = Params::default();
    let mut glyph_names = Vec::with_capacity(definitions.len());
    for definition in &definitions {
        let (contours, advance, lsb) = expand(&definition.skeleton, params)?;
        let mut glyph = Glyph::new(definition.name, advance);
        glyph.left_side_bearing = lsb;
        glyph.contours = contours;
        font.add_glyph(glyph);
        glyph_names.push(definition.name);
        if let Some(ch) = definition.ch {
            font.map(ch, (font.glyphs.len() - 1) as u16);
        }
    }

    let gid = |name: &str| -> Result<u16, FontError> {
        font.glyphs
            .iter()
            .position(|glyph| glyph.name == name)
            .map(|index| index as u16)
            .ok_or(FontError::Malformed("demo glyph lookup failed"))
    };

    font.fvar = build_axes();
    for axis in &font.fvar.axes {
        font.names.set(axis.name_id, axis.name.clone());
    }
    for instance in &font.fvar.instances {
        font.names.set(instance.name_id, instance.name.clone());
    }
    font.gdef = build_gdef(&font, gid)?;
    font.gsub = build_gsub(gid)?;
    font.gpos = build_gpos(&font, gid)?;
    font.gvar = build_gvar(&font, &definitions, params)?;
    font.validate()?;
    Ok(font)
}

fn build_axes() -> Fvar {
    let axes = vec![
        Axis {
            tag: AXIS_WEIGHT,
            min: 100.0,
            default: 400.0,
            max: 900.0,
            flags: 0,
            name_id: 256,
            name: "Weight".into(),
        },
        Axis {
            tag: AXIS_WIDTH,
            min: 75.0,
            default: 100.0,
            max: 125.0,
            flags: 0,
            name_id: 257,
            name: "Width".into(),
        },
        Axis {
            tag: AXIS_SLANT,
            min: 0.0,
            default: 0.0,
            max: 12.0,
            flags: 0,
            name_id: 258,
            name: "Slant".into(),
        },
    ];
    Fvar {
        axes,
        instances: vec![
            NamedInstance {
                name_id: 300,
                name: "Light".into(),
                coordinates: vec![100.0, 100.0, 0.0],
                flags: 0,
            },
            NamedInstance {
                name_id: 301,
                name: "Regular".into(),
                coordinates: vec![400.0, 100.0, 0.0],
                flags: 0,
            },
            NamedInstance {
                name_id: 302,
                name: "Bold".into(),
                coordinates: vec![700.0, 100.0, 0.0],
                flags: 0,
            },
            NamedInstance {
                name_id: 303,
                name: "Bold Italic".into(),
                coordinates: vec![700.0, 100.0, 12.0],
                flags: 0,
            },
        ],
    }
}

fn build_gdef(
    font: &Font,
    gid: impl Fn(&str) -> Result<u16, FontError>,
) -> Result<Gdef, FontError> {
    let mut gdef = Gdef::default();
    let mut mark_set = Vec::new();
    for (index, glyph) in font.glyphs.iter().enumerate() {
        let class = match glyph.name.as_str() {
            "acutecomb" => {
                mark_set.push(index as u16);
                GDEF_CLASS_MARK
            }
            "fi" | "fl" => GDEF_CLASS_LIGATURE,
            _ => GDEF_CLASS_BASE,
        };
        gdef.glyph_classes.insert(index as u16, class);
    }
    let mark = gid("acutecomb")?;
    gdef.mark_attach_classes.insert(mark, 1);
    gdef.mark_glyph_sets.push(mark_set);
    Ok(gdef)
}

fn script_records(feature_count: usize) -> Vec<ScriptRecord> {
    let lang_sys = LangSys {
        required_feature: None,
        features: (0..feature_count as u16).collect(),
    };
    vec![
        ScriptRecord {
            tag: *b"latn",
            default_lang: Some(lang_sys.clone()),
            languages: Vec::new(),
        },
        ScriptRecord {
            tag: *b"DFLT",
            default_lang: Some(lang_sys),
            languages: Vec::new(),
        },
    ]
}

fn build_gsub(gid: impl Fn(&str) -> Result<u16, FontError>) -> Result<Layout, FontError> {
    let f = gid("f")?;
    let i = gid("i")?;
    let l = gid("l")?;
    let fi = gid("fi")?;
    let fl = gid("fl")?;
    let g = gid("g")?;
    let g_alt = gid("g.alt")?;
    Ok(Layout {
        scripts: script_records(2),
        features: vec![
            FeatureRecord {
                tag: *b"liga",
                lookups: vec![0],
            },
            FeatureRecord {
                tag: *b"salt",
                lookups: vec![1],
            },
        ],
        lookups: vec![
            Lookup {
                flags: 0,
                mark_filtering_set: None,
                kind: LookupKind::Ligature {
                    coverage: vec![f],
                    sets: vec![vec![
                        Ligature {
                            components: vec![f, i],
                            glyph: fi,
                        },
                        Ligature {
                            components: vec![f, l],
                            glyph: fl,
                        },
                    ]],
                },
            },
            Lookup {
                flags: 0,
                mark_filtering_set: None,
                kind: LookupKind::Alternate {
                    coverage: vec![g],
                    alternates: vec![vec![g_alt]],
                },
            },
        ],
    })
}

fn build_gpos(
    font: &Font,
    gid: impl Fn(&str) -> Result<u16, FontError>,
) -> Result<Layout, FontError> {
    let mut left_classes = ClassDef::default();
    let mut right_classes = ClassDef::default();
    for (left, class) in [("A", 1u16), ("T", 2), ("Y", 3), ("L", 4)] {
        left_classes.insert(gid(left)?, class);
    }
    for (right, class) in [("V", 1u16), ("W", 1), ("Y", 1), ("T", 1), ("o", 2)] {
        right_classes.insert(gid(right)?, class);
    }
    let mut values = vec![vec![PairAdjustment::default(); 3]; 5];
    values[1][1] = PairAdjustment {
        first: ValueRecord::x_advance(-80),
        second: ValueRecord::default(),
    };
    values[2][2] = PairAdjustment {
        first: ValueRecord::x_advance(-50),
        second: ValueRecord::default(),
    };
    values[3][2] = PairAdjustment {
        first: ValueRecord::x_advance(-50),
        second: ValueRecord::default(),
    };
    values[4][1] = PairAdjustment {
        first: ValueRecord::x_advance(-60),
        second: ValueRecord::default(),
    };
    let mut class_coverage: Vec<u16> = font
        .glyphs
        .iter()
        .enumerate()
        .filter(|(_, glyph)| {
            !matches!(
                glyph.name.as_str(),
                "acutecomb" | "fi" | "fl" | ".notdef" | "space"
            )
        })
        .map(|(index, _)| index as u16)
        .collect();
    class_coverage.sort_unstable();

    let mut pair_coverage = vec![gid("T")?, gid("Y")?, gid("W")?];
    pair_coverage.sort_unstable();
    let mut pairs = Vec::new();
    for (first, second, value) in [("T", "a", -35), ("Y", "a", -30), ("W", "a", -25)] {
        pairs.push(PairEntry {
            first: gid(first)?,
            second: gid(second)?,
            value: PairAdjustment {
                first: ValueRecord::x_advance(value),
                second: ValueRecord::default(),
            },
        });
    }
    pairs.sort_by_key(|entry| (entry.first, entry.second));

    let mut base_coverage = Vec::new();
    let mut bases = Vec::new();
    for (index, glyph) in font.glyphs.iter().enumerate() {
        if glyph.name == "acutecomb" || glyph.name == "space" || glyph.name == ".notdef" {
            continue;
        }
        base_coverage.push(index as u16);
        let top = if matches!(glyph.name.as_str(), "b" | "d" | "f" | "h" | "k" | "l" | "t")
        {
            font.metrics.ascender as i16 - 40
        } else if glyph
            .name
            .as_bytes()
            .first()
            .is_some_and(u8::is_ascii_lowercase)
        {
            font.metrics.x_height as i16 + 40
        } else if glyph
            .name
            .as_bytes()
            .first()
            .is_some_and(u8::is_ascii_uppercase)
            || glyph
                .name
                .as_bytes()
                .first()
                .is_some_and(u8::is_ascii_digit)
        {
            font.metrics.cap_height as i16 + 40
        } else {
            380
        };
        let anchor = Anchor {
            x: (glyph.advance as i16) / 2,
            y: top,
        };
        let mut record = BaseRecord::default();
        record.anchors.insert(0, anchor);
        bases.push(record);
    }
    let mark = gid("acutecomb")?;
    let mark_lookup = Lookup {
        flags: 0,
        mark_filtering_set: None,
        kind: LookupKind::MarkBase(MarkBase {
            mark_coverage: vec![mark],
            base_coverage,
            marks: vec![MarkRecord {
                class: 0,
                anchor: Anchor { x: 90, y: 680 },
            }],
            bases,
        }),
    };
    Ok(Layout {
        scripts: script_records(2),
        features: vec![
            FeatureRecord {
                tag: *b"kern",
                lookups: vec![0, 1],
            },
            FeatureRecord {
                tag: *b"mark",
                lookups: vec![2],
            },
        ],
        lookups: vec![
            Lookup {
                flags: LOOKUP_FLAG_IGNORE_MARKS,
                mark_filtering_set: None,
                kind: LookupKind::PairClasses {
                    coverage: class_coverage,
                    class1: left_classes,
                    class2: right_classes,
                    values,
                },
            },
            Lookup {
                flags: LOOKUP_FLAG_IGNORE_MARKS,
                mark_filtering_set: None,
                kind: LookupKind::Pair {
                    coverage: pair_coverage,
                    pairs,
                },
            },
            mark_lookup,
        ],
    })
}

fn build_gvar(
    font: &Font,
    definitions: &[Definition],
    _base: Params,
) -> Result<Gvar, FontError> {
    let mut glyphs: Vec<Vec<TupleVariation>> = vec![Vec::new(); font.glyphs.len()];
    for (index, glyph) in font.glyphs.iter().enumerate() {
        let definitions = definitions
            .get(index)
            .ok_or(FontError::Malformed("demo definition mismatch"))?;
        let base_points = glyph.to_font_points(0.25)?;
        let base_total: usize = base_points.iter().map(Vec::len).sum();
        for axis in 0..3usize {
            for side in [-1.0f64, 1.0f64] {
                let mut params = Params::default();
                match axis {
                    0 => params.weight = if side < 0.0 { 100.0 } else { 900.0 },
                    1 => params.width = if side < 0.0 { 75.0 } else { 125.0 },
                    _ => params.slant = if side < 0.0 { 0.0 } else { 12.0 },
                }
                let (contours, advance, lsb) = expand(&definitions.skeleton, params)?;
                let variant_points = contours_to_points(&contours)?;
                let variant_total: usize = variant_points.iter().map(Vec::len).sum();
                if variant_total != base_total {
                    return Err(FontError::Malformed(
                        "demo variation point count mismatch",
                    ));
                }
                let mut deltas =
                    vec![glyph_font::Delta::default(); base_total + PHANTOM_POINTS];
                let mut point_index = 0usize;
                for (base_contour, variant_contour) in
                    base_points.iter().zip(variant_points.iter())
                {
                    for (base_point, variant_point) in
                        base_contour.iter().zip(variant_contour.iter())
                    {
                        let dx = (variant_point.point.x - base_point.point.x).round();
                        let dy = (variant_point.point.y - base_point.point.y).round();
                        deltas[point_index] = glyph_font::Delta {
                            x: dx.clamp(-32_768.0, 32_767.0) as i16,
                            y: dy.clamp(-32_768.0, 32_767.0) as i16,
                        };
                        point_index += 1;
                    }
                }
                let advance_delta = i32::from(advance) - i32::from(glyph.advance);
                let lsb_delta = i32::from(lsb) - i32::from(glyph.left_side_bearing);
                deltas[base_total].x = lsb_delta.clamp(-32_768, 32_767) as i16;
                deltas[base_total + 1].x =
                    (advance_delta + lsb_delta).clamp(-32_768, 32_767) as i16;
                if deltas
                    .iter()
                    .all(|delta| *delta == glyph_font::Delta::default())
                {
                    continue;
                }
                let mut peak = vec![0.0; 3];
                peak[axis] = side;
                glyphs[index].push(TupleVariation { peak, deltas });
            }
        }
    }
    Ok(Gvar { glyphs })
}

fn contours_to_points(contours: &[Contour]) -> Result<Vec<Vec<FontPoint>>, FontError> {
    let mut points = Vec::with_capacity(contours.len());
    for contour in contours {
        points.push(contour.to_font_points(0.25, MAX_CONTOUR_POINTS)?);
    }
    Ok(points)
}

fn expand(
    skeleton: &Skeleton,
    params: Params,
) -> Result<(Vec<Contour>, u16, i16), FontError> {
    let width_factor = params.width / 100.0;
    let slant = params.slant.to_radians().tan();
    let thickness = 70.0 + (params.weight - 100.0) / 800.0 * 120.0;
    let half = thickness * 0.5;
    let center = skeleton.advance * 0.5;
    let advance = (skeleton.advance * width_factor)
        .round()
        .clamp(0.0, 65_535.0) as u16;
    let mut contours = Vec::new();
    let mut min_x = f64::INFINITY;
    let mut add_polygon = |points: &[Point], contours: &mut Vec<Contour>| {
        let mut quantized = Vec::with_capacity(points.len());
        for point in points {
            let (x, y) = point.round_units();
            min_x = min_x.min(f64::from(x));
            quantized.push(Point::new(f64::from(x), f64::from(y)));
        }
        if quantized.len() < 3 {
            return;
        }
        let mut contour = Contour::new(quantized[0]);
        for point in &quantized[1..] {
            contour.line_to(*point);
        }
        contour.close();
        contours.push(contour);
    };
    for stroke in &skeleton.strokes {
        let mut transformed = Vec::with_capacity(stroke.len());
        for &(x, y) in stroke {
            let x = center + (x - center) * width_factor + y * slant;
            transformed.push(Point::new(x, y));
        }
        for pair in transformed.windows(2) {
            let a = pair[0];
            let b = pair[1];
            let dx = b.x - a.x;
            let dy = b.y - a.y;
            let length = dx.hypot(dy);
            if length < 0.01 {
                continue;
            }
            let nx = dy / length * half;
            let ny = -dx / length * half;
            add_polygon(
                &[
                    Point::new(a.x + nx, a.y + ny),
                    Point::new(b.x + nx, b.y + ny),
                    Point::new(b.x - nx, b.y - ny),
                    Point::new(a.x - nx, a.y - ny),
                ],
                &mut contours,
            );
        }
        for point in &transformed {
            let r = half * 1.12;
            add_polygon(
                &[
                    Point::new(point.x + r, point.y),
                    Point::new(point.x, point.y + r),
                    Point::new(point.x - r, point.y),
                    Point::new(point.x, point.y - r),
                ],
                &mut contours,
            );
        }
    }
    if contours.len() > 4_000 {
        return Err(FontError::LimitExceeded {
            what: "demo contours",
            limit: 4_000,
        });
    }
    let lsb = if min_x.is_finite() {
        min_x.clamp(-32_768.0, 32_767.0) as i16
    } else {
        0
    };
    Ok((contours, advance, lsb))
}

/// Machine-readable glyph inventory for docs and tests.
#[must_use]
pub fn demo_glyph_names() -> Vec<&'static str> {
    let mut names = vec![".notdef", "space"];
    names.extend(ASCII.iter().map(|(_, name)| *name));
    names.extend(["acutecomb", "fi", "fl", "g.alt"]);
    names
}

/// A stable mapping of demo code points to glyph names.
#[must_use]
pub fn demo_cmap_names() -> BTreeMap<char, &'static str> {
    let mut map = BTreeMap::new();
    map.insert(' ', "space");
    for (ch, name) in ASCII {
        map.insert(*ch, *name);
    }
    map.insert('\u{0301}', "acutecomb");
    map
}

#[cfg(test)]
mod tests {
    use super::*;
    use glyph_shape::{shape_text, ShapeOptions};

    #[test]
    fn demo_font_builds_and_round_trips() {
        let font = demo_font().expect("demo font");
        assert!(font.glyphs.len() > 90, "glyphs: {}", font.glyphs.len());
        assert_eq!(font.fvar.axes.len(), 3);
        assert_eq!(font.gsub.features.len(), 2);
        assert_eq!(font.gpos.features.len(), 2);
        assert!(!font.gvar.is_empty());
        let bytes = font.to_bytes().expect("write demo font");
        let parsed = Font::parse(&bytes).expect("parse demo font");
        assert_eq!(parsed.glyphs.len(), font.glyphs.len());
        let again = parsed.to_bytes().expect("rewrite");
        assert_eq!(bytes, again);
    }

    #[test]
    fn demo_font_shapes_text_features() {
        let font = demo_font().expect("demo font");
        let run = shape_text(&font, "fi", &ShapeOptions::default()).expect("shape");
        assert_eq!(run.glyph_count(), 1);
        let fi = font
            .glyphs
            .iter()
            .position(|glyph| glyph.name == "fi")
            .expect("fi") as u16;
        assert_eq!(run.glyph_ids(), [fi]);
        let kerning = shape_text(&font, "AV", &ShapeOptions::default()).expect("shape");
        assert!(
            kerning.width()
                < i64::from(
                    font.cmap
                        .lookup('A')
                        .map_or(0, |gid| font.glyphs[gid as usize].advance)
                        + 560
                )
        );
        let mark = shape_text(&font, "e\u{0301}", &ShapeOptions::default()).expect("shape");
        assert_eq!(mark.glyph_count(), 2);
        assert_ne!(mark.glyphs[1].x_offset, 0);
    }

    #[test]
    fn demo_axes_change_advances_and_outlines() {
        let font = demo_font().expect("demo font");
        let a = font.cmap.lookup('A').expect("A");
        let base = font.instance_advance(a, &[]);
        let wide = font.instance_advance(a, &[(*b"wdth", 125.0)]);
        assert!(wide > base);
        let base_outline = font.instance_outline(a, &[]).expect("outline");
        let bold = font
            .instance_outline(a, &[(*b"wght", 900.0)])
            .expect("bold outline");
        assert_ne!(base_outline, bold);
    }
}
