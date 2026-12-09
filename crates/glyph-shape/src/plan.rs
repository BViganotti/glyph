//! Script detection and feature/lookup planning.

use std::collections::BTreeSet;

use glyph_font::{Font, Layout, LookupKind, Tag};

pub const DEFAULT_FEATURES: [&[u8; 4]; 9] = [
    b"ccmp", b"locl", b"rlig", b"calt", b"clig", b"liga", b"kern", b"mark", b"mkmk",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    LeftToRight,
    RightToLeft,
}

#[derive(Clone, Debug)]
pub struct ShapeOptions {
    pub script: Option<Tag>,
    pub language: Option<Tag>,
    /// Features enabled in addition to the defaults.
    pub features: Vec<Tag>,
    pub disabled_features: Vec<Tag>,
    /// Alternate-substitution feature values, e.g. `salt` -> 1.
    pub feature_values: Vec<(Tag, u32)>,
    /// Axis tags and user-space values for variable metrics.
    pub variations: Vec<(Tag, f64)>,
    pub direction: Direction,
}

impl Default for ShapeOptions {
    fn default() -> Self {
        Self {
            script: None,
            language: None,
            features: Vec::new(),
            disabled_features: Vec::new(),
            feature_values: Vec::new(),
            variations: Vec::new(),
            direction: Direction::LeftToRight,
        }
    }
}

impl ShapeOptions {
    #[must_use]
    pub fn with_feature(mut self, tag: Tag) -> Self {
        self.features.push(tag);
        self
    }

    #[must_use]
    pub fn with_variation(mut self, tag: Tag, value: f64) -> Self {
        self.variations.push((tag, value));
        self
    }

    #[must_use]
    pub fn feature_value(&self, tag: Tag) -> u32 {
        self.feature_values
            .iter()
            .find_map(|(candidate, value)| (*candidate == tag).then_some(*value))
            .unwrap_or(0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LookupRun {
    pub lookup: usize,
    pub alternate: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShapePlan {
    pub script: Tag,
    pub language: Option<Tag>,
    pub gsub: Vec<LookupRun>,
    pub gpos: Vec<LookupRun>,
    pub apply_legacy_kern: bool,
    pub direction: Direction,
    pub enabled_features: BTreeSet<Tag>,
}

#[must_use]
pub fn detect_script(text: &str) -> Tag {
    for ch in text.chars() {
        let code = ch as u32;
        if (0x0370..=0x03ff).contains(&code) || (0x1f00..=0x1fff).contains(&code) {
            return *b"grek";
        }
        if (0x0400..=0x052f).contains(&code) {
            return *b"cyrl";
        }
        if ch.is_ascii_alphabetic()
            || (0x00c0..=0x024f).contains(&code)
            || (0x1e00..=0x1eff).contains(&code)
        {
            return *b"latn";
        }
    }
    *b"DFLT"
}

#[must_use]
pub fn enabled_features(options: &ShapeOptions) -> BTreeSet<Tag> {
    let mut enabled: BTreeSet<Tag> = DEFAULT_FEATURES.iter().map(|tag| **tag).collect();
    for tag in &options.features {
        enabled.insert(*tag);
    }
    for tag in &options.disabled_features {
        enabled.remove(tag);
    }
    enabled
}

fn plan_layout(
    layout: &Layout,
    options: &ShapeOptions,
    script: Tag,
    enabled: &BTreeSet<Tag>,
) -> Vec<LookupRun> {
    if layout.lookups.is_empty() {
        return Vec::new();
    }
    let mut selected: Vec<(usize, u32)> = Vec::new();
    let mut seen = BTreeSet::new();
    let language = options.language;
    let lang_sys = if layout.scripts.is_empty() {
        None
    } else {
        layout.lang_sys(Some(script), language)
    };
    let mut feature_indices: Vec<usize> = Vec::new();
    if let Some(lang_sys) = lang_sys {
        if let Some(required) = lang_sys.required_feature {
            feature_indices.push(required as usize);
        }
        for feature in &lang_sys.features {
            feature_indices.push(*feature as usize);
        }
    } else if layout.scripts.is_empty() {
        feature_indices.extend(0..layout.features.len());
    }
    for feature_index in feature_indices {
        let Some(feature) = layout.features.get(feature_index) else {
            continue;
        };
        let enabled_feature = enabled.contains(&feature.tag) || {
            // Required features are always applied.
            lang_sys
                .and_then(|sys| sys.required_feature)
                .is_some_and(|required| required as usize == feature_index)
        };
        if !enabled_feature {
            continue;
        }
        let value = options.feature_value(feature.tag);
        for lookup in &feature.lookups {
            let index = *lookup as usize;
            if index >= layout.lookups.len() {
                continue;
            }
            if seen.insert(index) {
                selected.push((index, value));
            }
        }
    }
    selected.sort_by_key(|(index, _)| *index);
    selected
        .into_iter()
        .map(|(lookup, alternate)| LookupRun { lookup, alternate })
        .collect()
}

#[must_use]
pub fn build_plan(font: &Font, text: &str, options: &ShapeOptions) -> ShapePlan {
    let script = options.script.unwrap_or_else(|| detect_script(text));
    let enabled = enabled_features(options);
    let gsub = plan_layout(&font.gsub, options, script, &enabled);
    let gpos = plan_layout(&font.gpos, options, script, &enabled);
    let gpos_has_kerning = gpos.iter().any(|run| {
        font.gpos.lookups.get(run.lookup).is_some_and(|lookup| {
            matches!(
                lookup.kind,
                LookupKind::Pair { .. } | LookupKind::PairClasses { .. }
            )
        })
    });
    let apply_legacy_kern = enabled.contains(&*b"kern") && !gpos_has_kerning;
    ShapePlan {
        script,
        language: options.language,
        gsub,
        gpos,
        apply_legacy_kern,
        direction: options.direction,
        enabled_features: enabled,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn script_detection_is_reasonable() {
        assert_eq!(detect_script("Hello"), *b"latn");
        assert_eq!(detect_script("Ωμέγα"), *b"grek");
        assert_eq!(detect_script("Привет"), *b"cyrl");
        assert_eq!(detect_script("123 !"), *b"DFLT");
    }

    #[test]
    fn default_features_include_ligatures_and_kerning() {
        let enabled = enabled_features(&ShapeOptions::default());
        assert!(enabled.contains(&*b"liga"));
        assert!(enabled.contains(&*b"kern"));
        assert!(enabled.contains(&*b"mark"));
    }

    #[test]
    fn disabling_features_removes_them() {
        let options = ShapeOptions {
            disabled_features: vec![*b"liga", *b"kern"],
            ..ShapeOptions::default()
        };
        let enabled = enabled_features(&options);
        assert!(!enabled.contains(&*b"liga"));
        assert!(!enabled.contains(&*b"kern"));
    }

    #[test]
    fn only_language_system_features_are_planned() {
        use glyph_font::{
            FeatureRecord, Font, LangSys, Layout, Lookup, LookupKind, ScriptRecord,
        };
        let mut font = Font::new("Plan Test");
        font.add_glyph(glyph_font::Glyph::new("g1", 500));
        font.gsub = Layout {
            scripts: vec![ScriptRecord {
                tag: *b"latn",
                default_lang: Some(LangSys {
                    required_feature: None,
                    features: vec![0],
                }),
                languages: Vec::new(),
            }],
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
                    kind: LookupKind::SingleSub {
                        coverage: vec![1],
                        substitutes: vec![1],
                    },
                },
                Lookup {
                    flags: 0,
                    mark_filtering_set: None,
                    kind: LookupKind::SingleSub {
                        coverage: vec![1],
                        substitutes: vec![1],
                    },
                },
            ],
        };
        let options = ShapeOptions::default().with_feature(*b"salt");
        let plan = build_plan(&font, "A", &options);
        assert_eq!(plan.gsub.len(), 1, "salt is not in the language system");
        let disabled = ShapeOptions {
            disabled_features: vec![*b"liga"],
            ..ShapeOptions::default()
        };
        assert!(build_plan(&font, "A", &disabled).gsub.is_empty());

        font.gsub.scripts[0]
            .default_lang
            .as_mut()
            .expect("lang")
            .required_feature = Some(1);
        let plan = build_plan(
            &font,
            "A",
            &ShapeOptions {
                disabled_features: vec![*b"liga"],
                ..ShapeOptions::default()
            },
        );
        assert_eq!(plan.gsub.len(), 1, "the required feature is always applied");
        assert_eq!(plan.gsub[0].lookup, 1);
    }

    #[test]
    fn extra_features_are_enabled() {
        let options = ShapeOptions::default().with_feature(*b"salt");
        assert!(enabled_features(&options).contains(&*b"salt"));
    }
}
