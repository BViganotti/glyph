//! Lookup-flag filtering shared by GSUB and GPOS application.

use glyph_font::{
    Gdef, GDEF_CLASS_BASE, GDEF_CLASS_COMPONENT, GDEF_CLASS_LIGATURE, GDEF_CLASS_MARK,
    LOOKUP_FLAG_IGNORE_BASE, LOOKUP_FLAG_IGNORE_LIGATURES, LOOKUP_FLAG_IGNORE_MARKS,
    LOOKUP_FLAG_MARK_ATTACHMENT_TYPE_MASK, LOOKUP_FLAG_USE_MARK_FILTERING_SET,
};

/// True when a lookup must skip this glyph under its flags and GDEF classes.
#[must_use]
pub fn glyph_ignored(gdef: &Gdef, flags: u16, mark_filtering_set: Option<u16>, glyph: u16) -> bool {
    let class = gdef.glyph_class(glyph);
    if flags & LOOKUP_FLAG_IGNORE_BASE != 0
        && matches!(class, GDEF_CLASS_BASE | GDEF_CLASS_COMPONENT)
    {
        return true;
    }
    if flags & LOOKUP_FLAG_IGNORE_LIGATURES != 0 && class == GDEF_CLASS_LIGATURE {
        return true;
    }
    if class == GDEF_CLASS_MARK {
        if flags & LOOKUP_FLAG_IGNORE_MARKS != 0 {
            return true;
        }
        let attach_type = (flags & LOOKUP_FLAG_MARK_ATTACHMENT_TYPE_MASK) >> 8;
        if attach_type != 0 && gdef.mark_attach_classes.class(glyph) != attach_type {
            return true;
        }
        if flags & LOOKUP_FLAG_USE_MARK_FILTERING_SET != 0 {
            if let Some(set) = mark_filtering_set {
                if !gdef.mark_set_contains(set, glyph) {
                    return true;
                }
            }
        }
    }
    false
}

/// Next buffer index after `from` that is not ignored.
#[must_use]
pub fn next_relevant(
    glyphs: &[crate::buffer::BufferGlyph],
    gdef: &Gdef,
    flags: u16,
    mark_filtering_set: Option<u16>,
    from: usize,
) -> Option<usize> {
    (from..glyphs.len()).find(|index| {
        !glyph_ignored(
            gdef,
            flags,
            mark_filtering_set,
            glyphs[*index].glyph_id,
        )
    })
}

/// Previous buffer index before `from` that is not ignored, scanning backwards.
#[must_use]
pub fn previous_relevant(
    glyphs: &[crate::buffer::BufferGlyph],
    gdef: &Gdef,
    flags: u16,
    mark_filtering_set: Option<u16>,
    from: usize,
) -> Option<usize> {
    (0..from).rev().find(|index| {
        !glyph_ignored(
            gdef,
            flags,
            mark_filtering_set,
            glyphs[*index].glyph_id,
        )
    })
}

/// Binary-search helper for sorted coverage arrays.
#[must_use]
pub fn coverage_index(coverage: &[u16], glyph: u16) -> Option<usize> {
    coverage.binary_search(&glyph).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use glyph_font::{ClassDef, Gdef};

    fn gdef() -> Gdef {
        let mut glyph_classes = ClassDef::default();
        glyph_classes.insert(1, GDEF_CLASS_BASE);
        glyph_classes.insert(2, GDEF_CLASS_LIGATURE);
        glyph_classes.insert(3, GDEF_CLASS_MARK);
        glyph_classes.insert(4, GDEF_CLASS_MARK);
        let mut mark_attach = ClassDef::default();
        mark_attach.insert(3, 1);
        mark_attach.insert(4, 2);
        Gdef {
            glyph_classes,
            mark_attach_classes: mark_attach,
            mark_glyph_sets: vec![vec![3]],
        }
    }

    #[test]
    fn flags_filter_classes() {
        let gdef = gdef();
        assert!(glyph_ignored(&gdef, LOOKUP_FLAG_IGNORE_BASE, None, 1));
        assert!(glyph_ignored(&gdef, LOOKUP_FLAG_IGNORE_LIGATURES, None, 2));
        assert!(glyph_ignored(&gdef, LOOKUP_FLAG_IGNORE_MARKS, None, 3));
        assert!(!glyph_ignored(&gdef, 0, None, 1));
        assert!(!glyph_ignored(&gdef, 0, None, 3));
    }

    #[test]
    fn mark_attachment_type_filters_marks() {
        let gdef = gdef();
        let flags = 1 << 8;
        assert!(!glyph_ignored(&gdef, flags, None, 3));
        assert!(glyph_ignored(&gdef, flags, None, 4));
        assert!(!glyph_ignored(&gdef, flags, None, 1));
    }

    #[test]
    fn mark_filtering_set_filters_marks() {
        let gdef = gdef();
        let flags = LOOKUP_FLAG_USE_MARK_FILTERING_SET;
        assert!(!glyph_ignored(&gdef, flags, Some(0), 3));
        assert!(glyph_ignored(&gdef, flags, Some(0), 4));
        assert!(!glyph_ignored(&gdef, flags, Some(0), 1));
    }

    #[test]
    fn relevant_neighbors_skip_ignored_glyphs() {
        let gdef = gdef();
        let glyphs: Vec<crate::buffer::BufferGlyph> = [1u16, 3, 2, 4]
            .iter()
            .map(|gid| crate::buffer::BufferGlyph {
                glyph_id: *gid,
                cluster: 0,
            })
            .collect();
        assert_eq!(
            next_relevant(&glyphs, &gdef, LOOKUP_FLAG_IGNORE_MARKS, None, 1),
            Some(2)
        );
        assert_eq!(
            previous_relevant(&glyphs, &gdef, LOOKUP_FLAG_IGNORE_MARKS, None, 3),
            Some(2)
        );
        assert_eq!(coverage_index(&[1, 3, 5], 3), Some(1));
        assert_eq!(coverage_index(&[1, 3, 5], 4), None);
    }
}
