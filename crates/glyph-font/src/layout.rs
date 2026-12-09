//! Typed OpenType layout structures shared by GSUB, GPOS and GDEF.
//!
//! Only the lookup types Glyph implements are represented. The writer emits one
//! subtable per lookup in the simplest valid format; the parser accepts the
//! same formats plus common coverage/class-definition variants. Multiple
//! subtables per lookup, contextual lookups and extension lookups are rejected
//! as unsupported rather than guessed.

use std::collections::{BTreeMap, BTreeSet};

use crate::binary::{Reader, Writer};
use crate::error::{
    FontError, MAX_CLASS_RANGES, MAX_GLYPHS, MAX_LAYOUT_RECORDS, MAX_LOOKUPS,
};
use crate::sfnt::Tag;

pub const LOOKUP_FLAG_RIGHT_TO_LEFT: u16 = 0x0001;
pub const LOOKUP_FLAG_IGNORE_BASE: u16 = 0x0002;
pub const LOOKUP_FLAG_IGNORE_LIGATURES: u16 = 0x0004;
pub const LOOKUP_FLAG_IGNORE_MARKS: u16 = 0x0008;
pub const LOOKUP_FLAG_USE_MARK_FILTERING_SET: u16 = 0x0010;
pub const LOOKUP_FLAG_MARK_ATTACHMENT_TYPE_MASK: u16 = 0xff00;

pub const GDEF_CLASS_BASE: u16 = 1;
pub const GDEF_CLASS_LIGATURE: u16 = 2;
pub const GDEF_CLASS_MARK: u16 = 3;
pub const GDEF_CLASS_COMPONENT: u16 = 4;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LangSys {
    pub required_feature: Option<u16>,
    pub features: Vec<u16>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LanguageSystem {
    pub tag: Tag,
    pub lang_sys: LangSys,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScriptRecord {
    pub tag: Tag,
    pub default_lang: Option<LangSys>,
    pub languages: Vec<LanguageSystem>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FeatureRecord {
    pub tag: Tag,
    pub lookups: Vec<u16>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ValueRecord {
    pub x_placement: i16,
    pub y_placement: i16,
    pub x_advance: i16,
    pub y_advance: i16,
}

impl ValueRecord {
    #[must_use]
    pub const fn x_advance(value: i16) -> Self {
        Self {
            x_placement: 0,
            y_placement: 0,
            x_advance: value,
            y_advance: 0,
        }
    }

    #[must_use]
    pub fn is_zero(self) -> bool {
        self == Self::default()
    }

    #[must_use]
    pub fn format_bits(self) -> u16 {
        let mut format = 0u16;
        if self.x_placement != 0 {
            format |= 0x0001;
        }
        if self.y_placement != 0 {
            format |= 0x0002;
        }
        if self.x_advance != 0 {
            format |= 0x0004;
        }
        if self.y_advance != 0 {
            format |= 0x0008;
        }
        format
    }

    pub fn write(&self, writer: &mut Writer, format: u16) {
        if format & 0x0001 != 0 {
            writer.i16(self.x_placement);
        }
        if format & 0x0002 != 0 {
            writer.i16(self.y_placement);
        }
        if format & 0x0004 != 0 {
            writer.i16(self.x_advance);
        }
        if format & 0x0008 != 0 {
            writer.i16(self.y_advance);
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PairAdjustment {
    pub first: ValueRecord,
    pub second: ValueRecord,
}

impl PairAdjustment {
    #[must_use]
    pub fn format_bits(self) -> u16 {
        self.first.format_bits() | self.second.format_bits()
    }

    pub fn write(&self, writer: &mut Writer, format: u16) {
        self.first.write(writer, format);
        self.second.write(writer, format);
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ligature {
    /// Full component sequence; the first entry must equal the coverage glyph.
    pub components: Vec<u16>,
    pub glyph: u16,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PairEntry {
    pub first: u16,
    pub second: u16,
    pub value: PairAdjustment,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Anchor {
    pub x: i16,
    pub y: i16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MarkRecord {
    pub class: u16,
    pub anchor: Anchor,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BaseRecord {
    /// Anchors by mark class. Missing classes have no attachment.
    pub anchors: BTreeMap<u16, Anchor>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MarkBase {
    pub mark_coverage: Vec<u16>,
    pub base_coverage: Vec<u16>,
    pub marks: Vec<MarkRecord>,
    pub bases: Vec<BaseRecord>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LookupKind {
    SingleSub {
        coverage: Vec<u16>,
        substitutes: Vec<u16>,
    },
    Alternate {
        coverage: Vec<u16>,
        alternates: Vec<Vec<u16>>,
    },
    Ligature {
        coverage: Vec<u16>,
        sets: Vec<Vec<Ligature>>,
    },
    SinglePos {
        coverage: Vec<u16>,
        values: Vec<ValueRecord>,
    },
    Pair {
        coverage: Vec<u16>,
        pairs: Vec<PairEntry>,
    },
    PairClasses {
        coverage: Vec<u16>,
        class1: ClassDef,
        class2: ClassDef,
        values: Vec<Vec<PairAdjustment>>,
    },
    MarkBase(MarkBase),
}

impl LookupKind {
    #[must_use]
    pub fn gsub_type(&self) -> Option<u16> {
        match self {
            LookupKind::SingleSub { .. } => Some(1),
            LookupKind::Alternate { .. } => Some(3),
            LookupKind::Ligature { .. } => Some(4),
            _ => None,
        }
    }

    #[must_use]
    pub fn gpos_type(&self) -> Option<u16> {
        match self {
            LookupKind::SinglePos { .. } => Some(1),
            LookupKind::Pair { .. } | LookupKind::PairClasses { .. } => Some(2),
            LookupKind::MarkBase(_) => Some(4),
            _ => None,
        }
    }

    pub fn validate(&self, glyph_count: usize) -> Result<(), FontError> {
        match self {
            LookupKind::SingleSub {
                coverage,
                substitutes,
            } => {
                validate_coverage(coverage, glyph_count)?;
                if coverage.len() != substitutes.len() {
                    return Err(FontError::Malformed(
                        "GSUB single substitution coverage length mismatch",
                    ));
                }
                for glyph in substitutes {
                    validate_gid(*glyph, glyph_count)?;
                }
            }
            LookupKind::Alternate {
                coverage,
                alternates,
            } => {
                validate_coverage(coverage, glyph_count)?;
                if coverage.len() != alternates.len() {
                    return Err(FontError::Malformed(
                        "GSUB alternate coverage length mismatch",
                    ));
                }
                for set in alternates {
                    if set.is_empty() {
                        return Err(FontError::Malformed("GSUB alternate set is empty"));
                    }
                    for glyph in set {
                        validate_gid(*glyph, glyph_count)?;
                    }
                }
            }
            LookupKind::Ligature { coverage, sets } => {
                validate_coverage(coverage, glyph_count)?;
                if coverage.len() != sets.len() {
                    return Err(FontError::Malformed(
                        "GSUB ligature coverage length mismatch",
                    ));
                }
                for (index, set) in sets.iter().enumerate() {
                    if set.is_empty() {
                        return Err(FontError::Malformed("GSUB ligature set is empty"));
                    }
                    for ligature in set {
                        if ligature.components.len() < 2 {
                            return Err(FontError::Malformed(
                                "GSUB ligature must have at least two components",
                            ));
                        }
                        if ligature.components.len() > 256 {
                            return Err(FontError::LimitExceeded {
                                what: "ligature components",
                                limit: 256,
                            });
                        }
                        if ligature.components[0] != coverage[index] {
                            return Err(FontError::Malformed(
                                "GSUB ligature first component does not match coverage",
                            ));
                        }
                        for glyph in &ligature.components {
                            validate_gid(*glyph, glyph_count)?;
                        }
                        validate_gid(ligature.glyph, glyph_count)?;
                    }
                }
            }
            LookupKind::SinglePos { coverage, values } => {
                validate_coverage(coverage, glyph_count)?;
                if coverage.len() != values.len() {
                    return Err(FontError::Malformed(
                        "GPOS single coverage length mismatch",
                    ));
                }
            }
            LookupKind::Pair { coverage, pairs } => {
                validate_coverage(coverage, glyph_count)?;
                let mut previous: Option<(u16, u16)> = None;
                for entry in pairs {
                    validate_gid(entry.first, glyph_count)?;
                    validate_gid(entry.second, glyph_count)?;
                    if !coverage.binary_search(&entry.first).is_ok() {
                        return Err(FontError::Malformed(
                            "GPOS pair first glyph is not in coverage",
                        ));
                    }
                    if let Some(previous) = previous {
                        if (entry.first, entry.second) <= previous {
                            return Err(FontError::Malformed(
                                "GPOS pair entries are not sorted and unique",
                            ));
                        }
                    }
                    previous = Some((entry.first, entry.second));
                }
            }
            LookupKind::PairClasses {
                coverage,
                class1,
                class2,
                values,
            } => {
                validate_coverage(coverage, glyph_count)?;
                class1.validate(glyph_count)?;
                class2.validate(glyph_count)?;
                let class1_count = class1.class_count() as usize;
                let class2_count = class2.class_count() as usize;
                if values.len() < class1_count {
                    return Err(FontError::Malformed(
                        "GPOS class pair matrix is too short",
                    ));
                }
                for row in values {
                    if row.len() < class2_count {
                        return Err(FontError::Malformed(
                            "GPOS class pair row is too short",
                        ));
                    }
                }
            }
            LookupKind::MarkBase(mark_base) => {
                validate_coverage(&mark_base.mark_coverage, glyph_count)?;
                validate_coverage(&mark_base.base_coverage, glyph_count)?;
                if mark_base.mark_coverage.len() != mark_base.marks.len() {
                    return Err(FontError::Malformed("GPOS mark coverage length mismatch"));
                }
                if mark_base.base_coverage.len() != mark_base.bases.len() {
                    return Err(FontError::Malformed("GPOS base coverage length mismatch"));
                }
                let classes = mark_base.class_count();
                for mark in &mark_base.marks {
                    if mark.class >= classes {
                        return Err(FontError::Malformed(
                            "GPOS mark class exceeds markClassCount",
                        ));
                    }
                }
                for base in &mark_base.bases {
                    for class in base.anchors.keys() {
                        if *class >= classes {
                            return Err(FontError::Malformed(
                                "GPOS base anchor class exceeds markClassCount",
                            ));
                        }
                    }
                }
            }
        }
        Ok(())
    }
}

impl MarkBase {
    #[must_use]
    pub fn class_count(&self) -> u16 {
        let mut count = 1u16;
        for mark in &self.marks {
            count = count.max(mark.class.saturating_add(1));
        }
        for base in &self.bases {
            for class in base.anchors.keys() {
                count = count.max(class.saturating_add(1));
            }
        }
        count
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Lookup {
    pub flags: u16,
    pub mark_filtering_set: Option<u16>,
    pub kind: LookupKind,
}

impl Lookup {
    pub fn validate(&self, glyph_count: usize) -> Result<(), FontError> {
        if self.flags & LOOKUP_FLAG_USE_MARK_FILTERING_SET != 0
            && self.mark_filtering_set.is_none()
        {
            return Err(FontError::Malformed(
                "lookup requests a mark filtering set but none is present",
            ));
        }
        if self.flags & LOOKUP_FLAG_USE_MARK_FILTERING_SET == 0
            && self.mark_filtering_set.is_some()
        {
            return Err(FontError::Malformed(
                "lookup has a mark filtering set but does not use it",
            ));
        }
        self.kind.validate(glyph_count)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Layout {
    pub scripts: Vec<ScriptRecord>,
    pub features: Vec<FeatureRecord>,
    pub lookups: Vec<Lookup>,
}

impl Layout {
    pub fn validate(&self, glyph_count: usize) -> Result<(), FontError> {
        if self.scripts.len() > MAX_LAYOUT_RECORDS {
            return Err(FontError::LimitExceeded {
                what: "layout scripts",
                limit: MAX_LAYOUT_RECORDS,
            });
        }
        if self.features.len() > MAX_LAYOUT_RECORDS {
            return Err(FontError::LimitExceeded {
                what: "layout features",
                limit: MAX_LAYOUT_RECORDS,
            });
        }
        if self.lookups.len() > MAX_LOOKUPS {
            return Err(FontError::LimitExceeded {
                what: "layout lookups",
                limit: MAX_LOOKUPS,
            });
        }
        let mut script_tags = BTreeSet::new();
        for script in &self.scripts {
            validate_tag(script.tag, "script tag")?;
            if !script_tags.insert(script.tag) {
                return Err(FontError::Malformed("duplicate script tag"));
            }
            if let Some(default_lang) = &script.default_lang {
                validate_lang_sys(default_lang, self.features.len())?;
            }
            let mut language_tags = BTreeSet::new();
            for language in &script.languages {
                validate_tag(language.tag, "language tag")?;
                if !language_tags.insert(language.tag) {
                    return Err(FontError::Malformed("duplicate language tag"));
                }
                validate_lang_sys(&language.lang_sys, self.features.len())?;
            }
        }
        let mut feature_tags = BTreeSet::new();
        for feature in &self.features {
            validate_tag(feature.tag, "feature tag")?;
            if !feature_tags.insert(feature.tag) {
                return Err(FontError::Malformed("duplicate feature tag"));
            }
            for lookup in &feature.lookups {
                if *lookup as usize >= self.lookups.len() {
                    return Err(FontError::Malformed("feature lookup index out of range"));
                }
            }
        }
        for lookup in &self.lookups {
            lookup.validate(glyph_count)?;
            if let Some(set) = lookup.mark_filtering_set {
                if set as usize >= 0x1_0000 {
                    return Err(FontError::Malformed("mark filtering set index overflow"));
                }
            }
        }
        Ok(())
    }

    #[must_use]
    pub fn feature_indices(&self, tag: Tag) -> Vec<u16> {
        self.features
            .iter()
            .enumerate()
            .filter_map(|(index, feature)| (feature.tag == tag).then_some(index as u16))
            .collect()
    }

    /// Features referenced by the selected script/language, falling back to the
    /// default language system and then to all features with the given tags.
    #[must_use]
    pub fn lang_sys(
        &self,
        script_tag: Option<Tag>,
        language_tag: Option<Tag>,
    ) -> Option<&LangSys> {
        let script = script_tag
            .and_then(|tag| self.scripts.iter().find(|script| script.tag == tag))
            .or_else(|| self.scripts.iter().find(|script| script.tag == *b"DFLT"))
            .or_else(|| self.scripts.first())?;
        if let Some(language_tag) = language_tag {
            if let Some(language) = script
                .languages
                .iter()
                .find(|language| language.tag == language_tag)
            {
                return Some(&language.lang_sys);
            }
        }
        script
            .default_lang
            .as_ref()
            .or_else(|| script.languages.first().map(|language| &language.lang_sys))
    }
}

fn validate_lang_sys(lang_sys: &LangSys, feature_count: usize) -> Result<(), FontError> {
    if let Some(required) = lang_sys.required_feature {
        if required as usize >= feature_count {
            return Err(FontError::Malformed("required feature index out of range"));
        }
    }
    if lang_sys.features.len() > MAX_LAYOUT_RECORDS {
        return Err(FontError::LimitExceeded {
            what: "language feature indices",
            limit: MAX_LAYOUT_RECORDS,
        });
    }
    for feature in &lang_sys.features {
        if *feature as usize >= feature_count {
            return Err(FontError::Malformed("language feature index out of range"));
        }
    }
    Ok(())
}

fn validate_tag(tag: Tag, what: &'static str) -> Result<(), FontError> {
    if tag.iter().any(|byte| *byte < 0x20 || *byte > 0x7e) {
        return Err(FontError::Malformed(what));
    }
    Ok(())
}

pub fn validate_gid(glyph: u16, glyph_count: usize) -> Result<(), FontError> {
    if usize::from(glyph) >= glyph_count {
        return Err(FontError::InvalidValue {
            what: "glyph index",
            value: i64::from(glyph),
        });
    }
    Ok(())
}

pub fn validate_coverage(coverage: &[u16], glyph_count: usize) -> Result<(), FontError> {
    if coverage.len() > MAX_GLYPHS {
        return Err(FontError::LimitExceeded {
            what: "coverage glyphs",
            limit: MAX_GLYPHS,
        });
    }
    let mut previous = None;
    for glyph in coverage {
        validate_gid(*glyph, glyph_count)?;
        if let Some(previous) = previous {
            if *glyph <= previous {
                return Err(FontError::Malformed("coverage is not sorted and unique"));
            }
        }
        previous = Some(*glyph);
    }
    Ok(())
}

/// Glyph-to-class mapping. Class zero is the default and may be omitted.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ClassDef {
    pub classes: BTreeMap<u16, u16>,
}

impl ClassDef {
    #[must_use]
    pub fn class(&self, glyph: u16) -> u16 {
        self.classes.get(&glyph).copied().unwrap_or(0)
    }

    pub fn insert(&mut self, glyph: u16, class: u16) {
        if class == 0 {
            self.classes.remove(&glyph);
        } else {
            self.classes.insert(glyph, class);
        }
    }

    #[must_use]
    pub fn class_count(&self) -> u16 {
        self.classes
            .values()
            .copied()
            .max()
            .map_or(1, |max| max.saturating_add(1))
    }

    pub fn validate(&self, glyph_count: usize) -> Result<(), FontError> {
        if self.classes.len() > MAX_GLYPHS {
            return Err(FontError::LimitExceeded {
                what: "class definition entries",
                limit: MAX_GLYPHS,
            });
        }
        for glyph in self.classes.keys() {
            validate_gid(*glyph, glyph_count)?;
        }
        Ok(())
    }
}

pub fn parse_coverage(bytes: &[u8], offset: u16) -> Result<Vec<u16>, FontError> {
    let offset = offset as usize;
    if offset == 0 || offset >= bytes.len() {
        return Err(FontError::Malformed("coverage offset outside subtable"));
    }
    let mut reader = Reader::new(&bytes[offset..]);
    let format = reader.u16()?;
    let mut coverage = Vec::new();
    match format {
        1 => {
            let count = reader.u16()? as usize;
            if count > MAX_GLYPHS {
                return Err(FontError::LimitExceeded {
                    what: "coverage glyphs",
                    limit: MAX_GLYPHS,
                });
            }
            coverage.reserve(count);
            let mut previous = None;
            for _ in 0..count {
                let glyph = reader.u16()?;
                if let Some(previous) = previous {
                    if glyph <= previous {
                        return Err(FontError::Malformed("coverage glyphs are not sorted"));
                    }
                }
                previous = Some(glyph);
                coverage.push(glyph);
            }
        }
        2 => {
            let count = reader.u16()? as usize;
            if count > MAX_CLASS_RANGES {
                return Err(FontError::LimitExceeded {
                    what: "coverage ranges",
                    limit: MAX_CLASS_RANGES,
                });
            }
            let mut expected_index = 0u32;
            let mut previous_end = None;
            for _ in 0..count {
                let start = reader.u16()?;
                let end = reader.u16()?;
                let start_index = reader.u32()?;
                if start > end {
                    return Err(FontError::Malformed("coverage range is inverted"));
                }
                if let Some(previous_end) = previous_end {
                    if start <= previous_end {
                        return Err(FontError::Malformed("coverage ranges overlap"));
                    }
                }
                previous_end = Some(end);
                if start_index != expected_index {
                    return Err(FontError::Malformed(
                        "coverage range startCoverageIndex is not contiguous",
                    ));
                }
                let length = u32::from(end - start) + 1;
                expected_index = expected_index
                    .checked_add(length)
                    .ok_or(FontError::Malformed("coverage length overflow"))?;
                if expected_index as usize > MAX_GLYPHS {
                    return Err(FontError::LimitExceeded {
                        what: "coverage glyphs",
                        limit: MAX_GLYPHS,
                    });
                }
                for glyph in start..=end {
                    coverage.push(glyph);
                }
            }
        }
        _ => return Err(FontError::Unsupported("coverage format")),
    }
    Ok(coverage)
}

pub fn write_coverage(coverage: &[u16]) -> Result<Vec<u8>, FontError> {
    if coverage.len() > u16::MAX as usize {
        return Err(FontError::LimitExceeded {
            what: "coverage glyphs",
            limit: u16::MAX as usize,
        });
    }
    for pair in coverage.windows(2) {
        if pair[0] >= pair[1] {
            return Err(FontError::Malformed("coverage is not sorted and unique"));
        }
    }
    let mut writer = Writer::with_capacity(4 + coverage.len() * 2);
    writer.u16(1);
    writer.u16(coverage.len() as u16);
    for glyph in coverage {
        writer.u16(*glyph);
    }
    Ok(writer.into_bytes())
}

pub fn parse_class_def(bytes: &[u8], offset: u16) -> Result<ClassDef, FontError> {
    let offset = offset as usize;
    if offset == 0 {
        return Ok(ClassDef::default());
    }
    if offset >= bytes.len() {
        return Err(FontError::Malformed(
            "class definition offset outside subtable",
        ));
    }
    let mut reader = Reader::new(&bytes[offset..]);
    let format = reader.u16()?;
    let mut classes = BTreeMap::new();
    match format {
        1 => {
            let start = reader.u16()?;
            let count = reader.u16()? as usize;
            if count > MAX_GLYPHS {
                return Err(FontError::LimitExceeded {
                    what: "class definition entries",
                    limit: MAX_GLYPHS,
                });
            }
            for index in 0..count {
                let class = reader.u16()?;
                let glyph = u32::from(start)
                    .checked_add(index as u32)
                    .ok_or(FontError::Malformed("class definition glyph overflow"))?;
                if glyph > u32::from(u16::MAX) {
                    return Err(FontError::Malformed("class definition glyph overflow"));
                }
                if class != 0 {
                    classes.insert(glyph as u16, class);
                }
            }
        }
        2 => {
            let count = reader.u16()? as usize;
            if count > MAX_CLASS_RANGES {
                return Err(FontError::LimitExceeded {
                    what: "class definition ranges",
                    limit: MAX_CLASS_RANGES,
                });
            }
            let mut previous_end = None;
            let mut work = 0usize;
            for _ in 0..count {
                let start = reader.u16()?;
                let end = reader.u16()?;
                let class = reader.u16()?;
                if start > end {
                    return Err(FontError::Malformed("class definition range is inverted"));
                }
                if let Some(previous_end) = previous_end {
                    if start <= previous_end {
                        return Err(FontError::Malformed(
                            "class definition ranges overlap",
                        ));
                    }
                }
                previous_end = Some(end);
                work += usize::from(end - start) + 1;
                if work > MAX_GLYPHS {
                    return Err(FontError::LimitExceeded {
                        what: "class definition glyphs",
                        limit: MAX_GLYPHS,
                    });
                }
                if class != 0 {
                    for glyph in start..=end {
                        classes.insert(glyph, class);
                    }
                }
            }
        }
        _ => return Err(FontError::Unsupported("class definition format")),
    }
    Ok(ClassDef { classes })
}

pub fn write_class_def(class_def: &ClassDef) -> Result<Vec<u8>, FontError> {
    if class_def.classes.is_empty() {
        return Ok(Vec::new());
    }
    let mut ranges: Vec<(u16, u16, u16)> = Vec::new();
    let mut iter = class_def.classes.iter();
    if let Some((&glyph, &class)) = iter.next() {
        let mut start = glyph;
        let mut end = glyph;
        let mut current_class = class;
        for (&glyph, &next_class) in iter {
            if glyph == end.saturating_add(1) && next_class == current_class {
                end = glyph;
            } else {
                ranges.push((start, end, current_class));
                start = glyph;
                end = glyph;
                current_class = next_class;
            }
        }
        ranges.push((start, end, current_class));
    }
    if ranges.len() > MAX_CLASS_RANGES {
        return Err(FontError::LimitExceeded {
            what: "class definition ranges",
            limit: MAX_CLASS_RANGES,
        });
    }
    let mut writer = Writer::with_capacity(4 + ranges.len() * 6);
    writer.u16(2);
    writer.u16(ranges.len() as u16);
    for (start, end, class) in ranges {
        writer.u16(start);
        writer.u16(end);
        writer.u16(class);
    }
    Ok(writer.into_bytes())
}

pub fn assemble_layout(
    scripts: &[ScriptRecord],
    features: &[FeatureRecord],
    lookup_list: &[u8],
) -> Result<Vec<u8>, FontError> {
    let script_bytes = write_script_list(scripts)?;
    let feature_bytes = write_feature_list(features)?;
    let script_offset = 10usize;
    let feature_offset = script_offset
        .checked_add(script_bytes.len())
        .ok_or(FontError::Malformed("GSUB/GPOS offset overflow"))?;
    let lookup_offset = feature_offset
        .checked_add(feature_bytes.len())
        .ok_or(FontError::Malformed("GSUB/GPOS offset overflow"))?;
    let script_offset =
        u16::try_from(script_offset).map_err(|_| FontError::LimitExceeded {
            what: "layout script list offset",
            limit: u16::MAX as usize,
        })?;
    let feature_offset =
        u16::try_from(feature_offset).map_err(|_| FontError::LimitExceeded {
            what: "layout feature list offset",
            limit: u16::MAX as usize,
        })?;
    let lookup_offset =
        u16::try_from(lookup_offset).map_err(|_| FontError::LimitExceeded {
            what: "layout lookup list offset",
            limit: u16::MAX as usize,
        })?;
    let mut writer = Writer::with_capacity(lookup_offset as usize + lookup_list.len());
    writer.u32(0x0001_0000);
    writer.u16(script_offset);
    writer.u16(feature_offset);
    writer.u16(lookup_offset);
    writer.bytes(&script_bytes);
    writer.bytes(&feature_bytes);
    writer.bytes(lookup_list);
    Ok(writer.into_bytes())
}

pub struct LayoutSlices<'a> {
    pub script_list: &'a [u8],
    pub feature_list: &'a [u8],
    pub lookup_list: &'a [u8],
}

pub fn split_layout(bytes: &[u8]) -> Result<LayoutSlices<'_>, FontError> {
    let mut reader = Reader::new(bytes);
    let version = reader.u32()?;
    if version != 0x0001_0000 {
        return Err(FontError::Unsupported("layout table version"));
    }
    let script_offset = reader.u16()? as usize;
    let feature_offset = reader.u16()? as usize;
    let lookup_offset = reader.u16()? as usize;
    for (what, offset) in [
        ("script", script_offset),
        ("feature", feature_offset),
        ("lookup", lookup_offset),
    ] {
        if offset < 10 || offset >= bytes.len() {
            return Err(FontError::Malformed(match what {
                "script" => "script list offset outside layout table",
                "feature" => "feature list offset outside layout table",
                _ => "lookup list offset outside layout table",
            }));
        }
    }
    Ok(LayoutSlices {
        script_list: &bytes[script_offset..],
        feature_list: &bytes[feature_offset..],
        lookup_list: &bytes[lookup_offset..],
    })
}

fn write_lang_sys(lang_sys: &LangSys) -> Result<Vec<u8>, FontError> {
    if lang_sys.features.len() > u16::MAX as usize {
        return Err(FontError::LimitExceeded {
            what: "language feature indices",
            limit: u16::MAX as usize,
        });
    }
    let mut writer = Writer::with_capacity(6 + lang_sys.features.len() * 2);
    writer.u16(0); // lookupOrderOffset
    writer.u16(lang_sys.required_feature.unwrap_or(0xffff));
    writer.u16(lang_sys.features.len() as u16);
    for feature in &lang_sys.features {
        writer.u16(*feature);
    }
    Ok(writer.into_bytes())
}

fn write_script(script: &ScriptRecord) -> Result<Vec<u8>, FontError> {
    let mut writer = Writer::with_capacity(4 + script.languages.len() * 6);
    writer.u16(0); // defaultLangSysOffset placeholder
    writer.u16(script.languages.len() as u16);
    for language in &script.languages {
        writer.tag(language.tag);
        writer.u16(0);
    }
    if let Some(default_lang) = &script.default_lang {
        let offset = writer.offset16_from(0)?;
        writer.set_u16(0, offset)?;
        let bytes = write_lang_sys(default_lang)?;
        writer.bytes(&bytes);
    }
    for (index, language) in script.languages.iter().enumerate() {
        let offset = writer.offset16_from(0)?;
        let position = 4 + index * 6 + 4;
        writer.set_u16(position, offset)?;
        let bytes = write_lang_sys(&language.lang_sys)?;
        writer.bytes(&bytes);
    }
    Ok(writer.into_bytes())
}

pub fn write_script_list(scripts: &[ScriptRecord]) -> Result<Vec<u8>, FontError> {
    if scripts.len() > u16::MAX as usize {
        return Err(FontError::LimitExceeded {
            what: "layout scripts",
            limit: u16::MAX as usize,
        });
    }
    let mut writer = Writer::with_capacity(2 + scripts.len() * 6);
    writer.u16(scripts.len() as u16);
    for script in scripts {
        writer.tag(script.tag);
        writer.u16(0);
    }
    for (index, script) in scripts.iter().enumerate() {
        let offset = writer.offset16_from(0)?;
        let position = 2 + index * 6 + 4;
        writer.set_u16(position, offset)?;
        let bytes = write_script(script)?;
        writer.bytes(&bytes);
    }
    Ok(writer.into_bytes())
}

fn write_feature(feature: &FeatureRecord) -> Result<Vec<u8>, FontError> {
    if feature.lookups.len() > u16::MAX as usize {
        return Err(FontError::LimitExceeded {
            what: "feature lookups",
            limit: u16::MAX as usize,
        });
    }
    let mut writer = Writer::with_capacity(4 + feature.lookups.len() * 2);
    writer.u16(0); // featureParamsOffset
    writer.u16(feature.lookups.len() as u16);
    for lookup in &feature.lookups {
        writer.u16(*lookup);
    }
    Ok(writer.into_bytes())
}

pub fn write_feature_list(features: &[FeatureRecord]) -> Result<Vec<u8>, FontError> {
    if features.len() > u16::MAX as usize {
        return Err(FontError::LimitExceeded {
            what: "layout features",
            limit: u16::MAX as usize,
        });
    }
    let mut writer = Writer::with_capacity(2 + features.len() * 6);
    writer.u16(features.len() as u16);
    for feature in features {
        writer.tag(feature.tag);
        writer.u16(0);
    }
    for (index, feature) in features.iter().enumerate() {
        let offset = writer.offset16_from(0)?;
        let position = 2 + index * 6 + 4;
        writer.set_u16(position, offset)?;
        let bytes = write_feature(feature)?;
        writer.bytes(&bytes);
    }
    Ok(writer.into_bytes())
}

pub fn parse_script_list(bytes: &[u8]) -> Result<Vec<ScriptRecord>, FontError> {
    let mut reader = Reader::new(bytes);
    let count = reader.u16()? as usize;
    if count > MAX_LAYOUT_RECORDS {
        return Err(FontError::LimitExceeded {
            what: "layout scripts",
            limit: MAX_LAYOUT_RECORDS,
        });
    }
    let mut records = Vec::with_capacity(count);
    for _ in 0..count {
        let tag = reader.tag()?;
        let offset = reader.u16()? as usize;
        records.push((tag, offset));
    }
    let mut scripts = Vec::with_capacity(count);
    let mut tags = BTreeSet::new();
    for (tag, offset) in records {
        if !tags.insert(tag) {
            return Err(FontError::Malformed("duplicate script tag"));
        }
        if offset < 2 || offset >= bytes.len() {
            return Err(FontError::Malformed("script offset outside script list"));
        }
        let script_bytes = &bytes[offset..];
        let mut script_reader = Reader::new(script_bytes);
        let default_offset = script_reader.u16()? as usize;
        let language_count = script_reader.u16()? as usize;
        if language_count > MAX_LAYOUT_RECORDS {
            return Err(FontError::LimitExceeded {
                what: "script languages",
                limit: MAX_LAYOUT_RECORDS,
            });
        }
        let mut language_records = Vec::with_capacity(language_count);
        for _ in 0..language_count {
            let language_tag = script_reader.tag()?;
            let lang_offset = script_reader.u16()? as usize;
            language_records.push((language_tag, lang_offset));
        }
        let default_lang = if default_offset == 0 {
            None
        } else {
            Some(parse_lang_sys(script_bytes, default_offset)?)
        };
        let mut languages = Vec::with_capacity(language_count);
        let mut language_tags = BTreeSet::new();
        for (language_tag, lang_offset) in language_records {
            if !language_tags.insert(language_tag) {
                return Err(FontError::Malformed("duplicate language tag"));
            }
            languages.push(LanguageSystem {
                tag: language_tag,
                lang_sys: parse_lang_sys(script_bytes, lang_offset)?,
            });
        }
        scripts.push(ScriptRecord {
            tag,
            default_lang,
            languages,
        });
    }
    Ok(scripts)
}

fn parse_lang_sys(bytes: &[u8], offset: usize) -> Result<LangSys, FontError> {
    if offset == 0 || offset >= bytes.len() {
        return Err(FontError::Malformed(
            "language system offset outside script",
        ));
    }
    let mut reader = Reader::new(&bytes[offset..]);
    let _lookup_order_offset = reader.u16()?;
    let required = reader.u16()?;
    let count = reader.u16()? as usize;
    if count > MAX_LAYOUT_RECORDS {
        return Err(FontError::LimitExceeded {
            what: "language feature indices",
            limit: MAX_LAYOUT_RECORDS,
        });
    }
    let mut features = Vec::with_capacity(count);
    for _ in 0..count {
        features.push(reader.u16()?);
    }
    Ok(LangSys {
        required_feature: (required != 0xffff).then_some(required),
        features,
    })
}

pub fn parse_feature_list(bytes: &[u8]) -> Result<Vec<FeatureRecord>, FontError> {
    let mut reader = Reader::new(bytes);
    let count = reader.u16()? as usize;
    if count > MAX_LAYOUT_RECORDS {
        return Err(FontError::LimitExceeded {
            what: "layout features",
            limit: MAX_LAYOUT_RECORDS,
        });
    }
    let mut records = Vec::with_capacity(count);
    for _ in 0..count {
        let tag = reader.tag()?;
        let offset = reader.u16()? as usize;
        records.push((tag, offset));
    }
    let mut features = Vec::with_capacity(count);
    let mut tags = BTreeSet::new();
    for (tag, offset) in records {
        if !tags.insert(tag) {
            return Err(FontError::Malformed("duplicate feature tag"));
        }
        if offset < 2 || offset >= bytes.len() {
            return Err(FontError::Malformed("feature offset outside feature list"));
        }
        let mut feature_reader = Reader::new(&bytes[offset..]);
        let _params_offset = feature_reader.u16()?;
        let lookup_count = feature_reader.u16()? as usize;
        if lookup_count > MAX_LOOKUPS {
            return Err(FontError::LimitExceeded {
                what: "feature lookups",
                limit: MAX_LOOKUPS,
            });
        }
        let mut lookups = Vec::with_capacity(lookup_count);
        for _ in 0..lookup_count {
            lookups.push(feature_reader.u16()?);
        }
        features.push(FeatureRecord { tag, lookups });
    }
    Ok(features)
}

pub fn build_lookup(
    lookup_type: u16,
    flags: u16,
    mark_filtering_set: Option<u16>,
    subtable: &[u8],
) -> Result<Vec<u8>, FontError> {
    let uses_set = flags & LOOKUP_FLAG_USE_MARK_FILTERING_SET != 0;
    if uses_set != mark_filtering_set.is_some() {
        return Err(FontError::Malformed(
            "lookup mark filtering set flag and value disagree",
        ));
    }
    let header_size = 8 + if uses_set { 2 } else { 0 };
    let mut writer = Writer::with_capacity(header_size + subtable.len());
    writer.u16(lookup_type);
    writer.u16(flags);
    writer.u16(1);
    writer.u16(header_size as u16);
    if let Some(set) = mark_filtering_set {
        writer.u16(set);
    }
    writer.bytes(subtable);
    Ok(writer.into_bytes())
}

pub fn build_lookup_list(lookups: &[Vec<u8>]) -> Result<Vec<u8>, FontError> {
    if lookups.len() > u16::MAX as usize {
        return Err(FontError::LimitExceeded {
            what: "layout lookups",
            limit: u16::MAX as usize,
        });
    }
    let mut writer = Writer::with_capacity(2 + lookups.len() * 2);
    writer.u16(lookups.len() as u16);
    for _ in lookups {
        writer.u16(0);
    }
    for (index, lookup) in lookups.iter().enumerate() {
        let offset = writer.offset16_from(0)?;
        writer.set_u16(2 + index * 2, offset)?;
        writer.bytes(lookup);
    }
    Ok(writer.into_bytes())
}

#[derive(Clone, Debug)]
pub struct RawLookup {
    pub lookup_type: u16,
    pub flags: u16,
    pub mark_filtering_set: Option<u16>,
    pub subtable: Vec<u8>,
}

pub fn parse_lookup_records(bytes: &[u8]) -> Result<Vec<RawLookup>, FontError> {
    let mut reader = Reader::new(bytes);
    let count = reader.u16()? as usize;
    if count > MAX_LOOKUPS {
        return Err(FontError::LimitExceeded {
            what: "layout lookups",
            limit: MAX_LOOKUPS,
        });
    }
    let mut offsets = Vec::with_capacity(count);
    for _ in 0..count {
        offsets.push(reader.u16()? as usize);
    }
    let mut lookups = Vec::with_capacity(count);
    for &offset in &offsets {
        if offset < 2 || offset >= bytes.len() {
            return Err(FontError::Malformed("lookup offset outside lookup list"));
        }
        // Bound a lookup by the next lookup's offset so a malformed subtable
        // cannot read into a neighboring lookup.
        let boundary = offsets
            .iter()
            .filter(|candidate| **candidate > offset)
            .min()
            .copied()
            .unwrap_or(bytes.len())
            .min(bytes.len());
        if boundary <= offset {
            return Err(FontError::Malformed("overlapping lookup offsets"));
        }
        let lookup_bytes = &bytes[offset..boundary];
        let mut lookup_reader = Reader::new(lookup_bytes);
        let lookup_type = lookup_reader.u16()?;
        let flags = lookup_reader.u16()?;
        let subtable_count = lookup_reader.u16()? as usize;
        if subtable_count == 0 {
            return Err(FontError::Malformed("lookup has no subtables"));
        }
        if subtable_count > 1 {
            return Err(FontError::Unsupported("multiple subtables per lookup"));
        }
        let subtable_offset = lookup_reader.u16()? as usize;
        let mark_filtering_set = if flags & LOOKUP_FLAG_USE_MARK_FILTERING_SET != 0 {
            Some(lookup_reader.u16()?)
        } else {
            None
        };
        let header_size = if mark_filtering_set.is_some() { 10 } else { 8 };
        if subtable_offset < header_size || subtable_offset >= lookup_bytes.len() {
            return Err(FontError::Malformed(
                "lookup subtable offset outside lookup",
            ));
        }
        lookups.push(RawLookup {
            lookup_type,
            flags,
            mark_filtering_set,
            subtable: lookup_bytes[subtable_offset..].to_vec(),
        });
    }
    Ok(lookups)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_layout() -> Layout {
        Layout {
            scripts: vec![ScriptRecord {
                tag: *b"latn",
                default_lang: Some(LangSys {
                    required_feature: None,
                    features: vec![0, 1],
                }),
                languages: vec![LanguageSystem {
                    tag: *b"TRK ",
                    lang_sys: LangSys {
                        required_feature: Some(0),
                        features: vec![1],
                    },
                }],
            }],
            features: vec![
                FeatureRecord {
                    tag: *b"liga",
                    lookups: vec![0],
                },
                FeatureRecord {
                    tag: *b"kern",
                    lookups: vec![1],
                },
            ],
            lookups: Vec::new(),
        }
    }

    #[test]
    fn script_and_feature_lists_round_trip() {
        let layout = sample_layout();
        let scripts = write_script_list(&layout.scripts).expect("scripts");
        let features = write_feature_list(&layout.features).expect("features");
        assert_eq!(
            parse_script_list(&scripts).expect("parse scripts"),
            layout.scripts
        );
        assert_eq!(
            parse_feature_list(&features).expect("parse features"),
            layout.features
        );
    }

    #[test]
    fn coverage_round_trip() {
        for coverage in [vec![], vec![1], vec![1, 3, 5, 9]] {
            let bytes = write_coverage(&coverage).expect("write");
            // Offset 0 is reserved, so wrap the coverage in a two-byte header.
            let mut subtable = Writer::new();
            subtable.u16(0);
            subtable.bytes(&bytes);
            let parsed = parse_coverage(subtable.as_slice(), 2).expect("parse");
            assert_eq!(parsed, coverage);
        }
    }

    #[test]
    fn class_def_round_trip_and_ranges() {
        let mut class_def = ClassDef::default();
        class_def.insert(1, 2);
        class_def.insert(2, 2);
        class_def.insert(3, 2);
        class_def.insert(10, 5);
        let bytes = write_class_def(&class_def).expect("write");
        let mut subtable = Writer::new();
        subtable.u16(0);
        subtable.bytes(&bytes);
        let parsed = parse_class_def(subtable.as_slice(), 2).expect("parse");
        assert_eq!(parsed, class_def);
        assert_eq!(parsed.class_count(), 6);
        let coverage = parse_coverage(
            &{
                let mut writer = Writer::new();
                writer.u16(0);
                let bytes = write_coverage(&[1, 2, 3]).expect("coverage");
                writer.bytes(&bytes);
                writer.into_bytes()
            },
            2,
        )
        .expect("coverage");
        assert_eq!(coverage, [1, 2, 3]);
    }

    #[test]
    fn class_def_parser_accepts_format1() {
        let mut writer = Writer::new();
        writer.u16(1);
        writer.u16(4);
        writer.u16(3);
        writer.u16(2);
        writer.u16(2);
        writer.u16(7);
        let mut subtable = Writer::new();
        subtable.u16(0);
        subtable.bytes(writer.as_slice());
        let parsed = parse_class_def(subtable.as_slice(), 2).expect("parse");
        assert_eq!(parsed.class(4), 2);
        assert_eq!(parsed.class(5), 2);
        assert_eq!(parsed.class(6), 7);
        assert_eq!(parsed.class(7), 0);
    }

    #[test]
    fn layout_validation_rejects_dangling_references() {
        let mut layout = sample_layout();
        layout.features[0].lookups.push(9);
        assert!(layout.validate(10).is_err());
        layout.features[0].lookups.clear();
        layout.scripts[0]
            .default_lang
            .as_mut()
            .expect("lang")
            .features = vec![9];
        assert!(layout.validate(10).is_err());
    }

    #[test]
    fn lookup_list_round_trip() {
        let subtable = vec![1u8, 2, 3, 4];
        let lookup = build_lookup(1, 0, None, &subtable).expect("lookup");
        let list = build_lookup_list(&[lookup]).expect("list");
        let parsed = parse_lookup_records(&list).expect("parse");
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].lookup_type, 1);
        assert_eq!(parsed[0].subtable, subtable);
    }

    #[test]
    fn mark_filtering_set_round_trip() {
        let lookup = build_lookup(4, LOOKUP_FLAG_USE_MARK_FILTERING_SET, Some(3), &[0, 1])
            .expect("lookup");
        let list = build_lookup_list(&[lookup]).expect("list");
        let parsed = parse_lookup_records(&list).expect("parse");
        assert_eq!(parsed[0].mark_filtering_set, Some(3));
    }

    #[test]
    fn language_system_fallback() {
        let layout = sample_layout();
        assert_eq!(
            layout
                .lang_sys(Some(*b"latn"), Some(*b"TRK "))
                .expect("lang")
                .features,
            [1]
        );
        assert_eq!(
            layout
                .lang_sys(Some(*b"grek"), None)
                .expect("fallback")
                .features,
            [0, 1]
        );
    }
}
