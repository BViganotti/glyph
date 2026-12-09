//! Shared in-repo fixtures for acceptance tests. No external font data.

#![allow(dead_code)]
#![allow(non_upper_case_globals)]

pub mod studio;

use glyph_font::{
    Anchor, Axis, BaseRecord, ClassDef, Delta, FeatureRecord, Font, Fvar, Gdef, Glyph,
    Gvar, Kerning, LangSys, Layout, Ligature, Lookup, LookupKind, MarkBase, MarkRecord,
    PairAdjustment, PairEntry, ScriptRecord, TupleVariation, ValueRecord, GDEF_CLASS_BASE,
    GDEF_CLASS_LIGATURE, GDEF_CLASS_MARK, LOOKUP_FLAG_IGNORE_MARKS, PHANTOM_POINTS,
};
use glyph_geometry::{Contour, Point};

pub const GID_NOTDEF: u16 = 0;
pub const GID_A: u16 = 1;
pub const GID_B: u16 = 2;
pub const GID_V: u16 = 3;
pub const GID_T: u16 = 4;
pub const GID_O: u16 = 5;
pub const GID_F: u16 = 6;
pub const GID_I: u16 = 7;
pub const GID_L: u16 = 8;
pub const GID_SPACE: u16 = 9;
pub const GID_ACUTE: u16 = 10;
pub const GID_FI: u16 = 11;
pub const GID_FL: u16 = 12;
pub const GID_a: u16 = 13;
pub const GID_a_ALT: u16 = 14;
pub const GID_g: u16 = 15;
pub const GID_g_ALT: u16 = 16;

pub const BASE_ADVANCE: [(u16, i32); 17] = [
    (GID_NOTDEF, 500),
    (GID_A, 600),
    (GID_B, 550),
    (GID_V, 560),
    (GID_T, 580),
    (GID_O, 520),
    (GID_F, 300),
    (GID_I, 270),
    (GID_L, 270),
    (GID_SPACE, 250),
    (GID_ACUTE, 0),
    (GID_FI, 500),
    (GID_FL, 500),
    (GID_a, 530),
    (GID_a_ALT, 530),
    (GID_g, 550),
    (GID_g_ALT, 550),
];

pub fn base_advance(gid: u16) -> i32 {
    BASE_ADVANCE
        .iter()
        .find_map(|(candidate, advance)| (*candidate == gid).then_some(*advance))
        .unwrap_or(500)
}

fn rectangle(x0: f64, y0: f64, x1: f64, y1: f64) -> Contour {
    let mut contour = Contour::new(Point::new(x0, y0));
    contour.line_to(Point::new(x1, y0));
    contour.line_to(Point::new(x1, y1));
    contour.line_to(Point::new(x0, y1));
    contour.close();
    contour
}

fn glyph(name: &str, advance: u16, outline: bool, lsb: i16) -> Glyph {
    let mut glyph = Glyph::new(name, advance);
    glyph.left_side_bearing = lsb;
    if outline {
        glyph
            .contours
            .push(rectangle(lsb as f64, 0.0, f64::from(advance) - 40.0, 700.0));
    }
    glyph
}

/// Compact fixture font exercising cmap, GSUB, GPOS, GDEF, fvar/gvar, kern and
/// all three simple layout lookup families.
pub fn fixture_font() -> Font {
    let mut font = Font::new("Glyph Fixture");
    font.glyphs.clear();
    let definitions = [
        (".notdef", 500u16, true, 20i16),
        ("A", 600, true, 20),
        ("B", 550, true, 20),
        ("V", 560, true, 20),
        ("T", 580, true, 20),
        ("o", 520, true, 25),
        ("f", 300, true, 20),
        ("i", 270, true, 65),
        ("l", 270, true, 65),
        ("space", 250, false, 0),
        ("acutecomb", 0, false, 0),
        ("fi", 500, false, 20),
        ("fl", 500, false, 20),
        ("a", 530, true, 30),
        ("a.alt", 530, true, 30),
        ("g", 550, true, 25),
        ("g.alt", 550, true, 25),
    ];
    for (name, advance, outline, lsb) in definitions {
        font.add_glyph(glyph(name, advance, outline, lsb));
    }
    for (ch, gid) in [
        ('A', GID_A),
        ('B', GID_B),
        ('V', GID_V),
        ('T', GID_T),
        ('o', GID_O),
        ('f', GID_F),
        ('i', GID_I),
        ('l', GID_L),
        (' ', GID_SPACE),
        ('\u{0301}', GID_ACUTE),
        ('a', GID_a),
        ('g', GID_g),
    ] {
        font.map(ch, gid);
    }

    font.kerning = Kerning::new();
    font.kerning.insert(GID_V, GID_B, -15);

    let mut gdef = Gdef::default();
    for gid in [
        GID_NOTDEF, GID_A, GID_B, GID_V, GID_T, GID_O, GID_F, GID_I, GID_L, GID_SPACE,
        GID_a, GID_a_ALT, GID_g, GID_g_ALT,
    ] {
        gdef.glyph_classes.insert(gid, GDEF_CLASS_BASE);
    }
    gdef.glyph_classes.insert(GID_FI, GDEF_CLASS_LIGATURE);
    gdef.glyph_classes.insert(GID_FL, GDEF_CLASS_LIGATURE);
    gdef.glyph_classes.insert(GID_ACUTE, GDEF_CLASS_MARK);
    gdef.mark_attach_classes.insert(GID_ACUTE, 1);
    gdef.mark_glyph_sets.push(vec![GID_ACUTE]);
    font.gdef = gdef;

    let scripts = || {
        let lang_sys = LangSys {
            required_feature: None,
            features: vec![0, 1, 2],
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
    };

    font.gsub = Layout {
        scripts: scripts(),
        features: vec![
            FeatureRecord {
                tag: *b"liga",
                lookups: vec![0],
            },
            FeatureRecord {
                tag: *b"salt",
                lookups: vec![1],
            },
            FeatureRecord {
                tag: *b"ss01",
                lookups: vec![2],
            },
        ],
        lookups: vec![
            Lookup {
                flags: 0,
                mark_filtering_set: None,
                kind: LookupKind::Ligature {
                    coverage: vec![GID_F],
                    sets: vec![vec![
                        Ligature {
                            components: vec![GID_F, GID_I],
                            glyph: GID_FI,
                        },
                        Ligature {
                            components: vec![GID_F, GID_L],
                            glyph: GID_FL,
                        },
                    ]],
                },
            },
            Lookup {
                flags: 0,
                mark_filtering_set: None,
                kind: LookupKind::Alternate {
                    coverage: vec![GID_a, GID_g],
                    alternates: vec![vec![GID_a_ALT], vec![GID_g_ALT]],
                },
            },
            Lookup {
                flags: 0,
                mark_filtering_set: None,
                kind: LookupKind::SingleSub {
                    coverage: vec![GID_A],
                    substitutes: vec![GID_B],
                },
            },
        ],
    };

    let mut class1 = ClassDef::default();
    class1.insert(GID_A, 1);
    class1.insert(GID_T, 2);
    let mut class2 = ClassDef::default();
    class2.insert(GID_V, 1);
    class2.insert(GID_O, 2);
    let mut values = vec![vec![PairAdjustment::default(); 3]; 3];
    values[1][1] = PairAdjustment {
        first: ValueRecord::x_advance(-80),
        second: ValueRecord::default(),
    };
    values[2][2] = PairAdjustment {
        first: ValueRecord::x_advance(-50),
        second: ValueRecord::default(),
    };
    let mut base_coverage = vec![GID_A, GID_O, GID_a];
    base_coverage.sort_unstable();
    let mut bases = Vec::new();
    for gid in &base_coverage {
        let mut record = BaseRecord::default();
        record.anchors.insert(
            0,
            Anchor {
                x: (base_advance(*gid) / 2) as i16,
                y: 720,
            },
        );
        bases.push(record);
    }
    font.gpos = Layout {
        scripts: scripts(),
        features: vec![
            FeatureRecord {
                tag: *b"kern",
                lookups: vec![0, 1],
            },
            FeatureRecord {
                tag: *b"mark",
                lookups: vec![2],
            },
            FeatureRecord {
                tag: *b"dist",
                lookups: vec![3],
            },
        ],
        lookups: vec![
            Lookup {
                flags: LOOKUP_FLAG_IGNORE_MARKS,
                mark_filtering_set: None,
                kind: LookupKind::PairClasses {
                    coverage: vec![
                        GID_A, GID_B, GID_V, GID_T, GID_O, GID_F, GID_I, GID_L, GID_a,
                        GID_g,
                    ],
                    class1,
                    class2,
                    values,
                },
            },
            Lookup {
                flags: LOOKUP_FLAG_IGNORE_MARKS,
                mark_filtering_set: None,
                kind: LookupKind::Pair {
                    coverage: vec![GID_B],
                    pairs: vec![PairEntry {
                        first: GID_B,
                        second: GID_A,
                        value: PairAdjustment {
                            first: ValueRecord::x_advance(-30),
                            second: ValueRecord::default(),
                        },
                    }],
                },
            },
            Lookup {
                flags: 0,
                mark_filtering_set: None,
                kind: LookupKind::MarkBase(MarkBase {
                    mark_coverage: vec![GID_ACUTE],
                    base_coverage,
                    marks: vec![MarkRecord {
                        class: 0,
                        anchor: Anchor { x: 5, y: 10 },
                    }],
                    bases,
                }),
            },
            Lookup {
                flags: 0,
                mark_filtering_set: None,
                kind: LookupKind::SinglePos {
                    coverage: vec![GID_A],
                    values: vec![ValueRecord::x_advance(-20)],
                },
            },
        ],
    };

    let mut axis = Axis::new(*b"wght", 100.0, 400.0, 900.0, "Weight");
    axis.name_id = 256;
    font.fvar = Fvar {
        axes: vec![axis],
        instances: Vec::new(),
    };
    font.names.set(256, "Weight");
    let mut gvar = Gvar {
        glyphs: vec![Vec::new(); font.glyphs.len()],
    };
    for (gid, glyph) in font.glyphs.iter().enumerate() {
        let total = glyph.point_count().expect("fixture points");
        let mut deltas = vec![Delta::default(); total + PHANTOM_POINTS];
        if gid as u16 == GID_A {
            for delta in deltas.iter_mut().take(total) {
                delta.x = 5;
            }
        }
        deltas[total + 1].x = 50; // advance +50 at the maximum
        gvar.glyphs[gid].push(TupleVariation {
            peak: vec![1.0],
            deltas,
        });
    }
    font.gvar = gvar;
    font.metrics.x_height = 500;
    font.metrics.cap_height = 700;
    font.names.set(4, "Glyph Fixture Regular");
    font.validate().expect("fixture font must be valid");
    font
}

#[must_use]
pub fn cmap_gid(ch: char) -> u16 {
    match ch {
        'A' => GID_A,
        'B' => GID_B,
        'V' => GID_V,
        'T' => GID_T,
        'o' => GID_O,
        'f' => GID_F,
        'i' => GID_I,
        'l' => GID_L,
        ' ' => GID_SPACE,
        '\u{0301}' => GID_ACUTE,
        'a' => GID_a,
        'g' => GID_g,
        _ => GID_NOTDEF,
    }
}

#[must_use]
pub fn is_mark(gid: u16) -> bool {
    gid == GID_ACUTE
}

/// Independent, deliberately small reference shaper for the fixture font.
/// It knows only the fixture's intended rules, not the production tables or
/// application code. Used to cross-check 100 shaping fixtures.
#[derive(Clone, Copy, Debug)]
pub struct ReferenceOptions {
    pub liga: bool,
    pub salt: bool,
    pub ss01: bool,
    pub kern: bool,
    pub mark: bool,
    pub dist: bool,
    pub weight_max: bool,
}

impl Default for ReferenceOptions {
    fn default() -> Self {
        Self {
            liga: true,
            salt: false,
            ss01: false,
            kern: true,
            mark: true,
            dist: false,
            weight_max: false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReferenceGlyph {
    pub gid: u16,
    pub cluster: u32,
    pub advance: i32,
}

pub fn reference_shape(text: &str, options: ReferenceOptions) -> Vec<ReferenceGlyph> {
    let mut glyphs: Vec<ReferenceGlyph> = Vec::new();
    let mut previous_cluster: Option<u32> = None;
    for (index, ch) in text.chars().enumerate() {
        let gid = cmap_gid(ch);
        let mark = is_mark(gid) || ch == '\u{0301}';
        let cluster = if mark {
            previous_cluster.unwrap_or(index as u32)
        } else {
            index as u32
        };
        glyphs.push(ReferenceGlyph {
            gid,
            cluster,
            advance: base_advance(gid),
        });
        previous_cluster = Some(cluster);
    }

    if options.liga {
        let mut index = 0usize;
        while index + 1 < glyphs.len() {
            let first = glyphs[index].gid;
            let second = glyphs[index + 1].gid;
            let ligature = if first == GID_F && second == GID_I {
                Some(GID_FI)
            } else if first == GID_F && second == GID_L {
                Some(GID_FL)
            } else {
                None
            };
            if let Some(ligature) = ligature {
                let cluster = glyphs[index].cluster.min(glyphs[index + 1].cluster);
                glyphs[index].gid = ligature;
                glyphs[index].cluster = cluster;
                glyphs.remove(index + 1);
            }
            index += 1;
        }
    }
    if options.salt {
        for glyph in &mut glyphs {
            if glyph.gid == GID_a {
                glyph.gid = GID_a_ALT;
            } else if glyph.gid == GID_g {
                glyph.gid = GID_g_ALT;
            }
        }
    }
    if options.ss01 {
        for glyph in &mut glyphs {
            if glyph.gid == GID_A {
                glyph.gid = GID_B;
            }
        }
    }
    // GPOS initializes advances after substitution, so reference metrics are
    // those of the final glyph, not the input characters.
    for glyph in &mut glyphs {
        glyph.advance = base_advance(glyph.gid);
    }

    if options.kern {
        for index in 0..glyphs.len() {
            if glyphs[index].gid == GID_ACUTE {
                continue;
            }
            let mut next = index + 1;
            while next < glyphs.len() && glyphs[next].gid == GID_ACUTE {
                next += 1;
            }
            if next >= glyphs.len() {
                continue;
            }
            let first = glyphs[index].gid;
            let second = glyphs[next].gid;
            let mut value = 0;
            if first == GID_A && second == GID_V {
                value -= 80;
            }
            if first == GID_T && second == GID_O {
                value -= 50;
            }
            if first == GID_B && second == GID_A {
                value -= 30;
            }
            glyphs[index].advance += value;
        }
    }
    if options.dist {
        for glyph in &mut glyphs {
            if glyph.gid == GID_A {
                glyph.advance -= 20;
            }
        }
    }
    if options.weight_max {
        for glyph in &mut glyphs {
            glyph.advance += 50;
        }
    }
    let _ = options.mark;
    glyphs
}
