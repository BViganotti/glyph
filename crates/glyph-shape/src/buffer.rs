//! Shaping buffer with cluster-preserving edits.

use crate::error::ShapeError;

pub const MAX_BUFFER_GLYPHS: usize = 100_000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BufferGlyph {
    pub glyph_id: u16,
    pub cluster: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Buffer {
    pub glyphs: Vec<BufferGlyph>,
}

impl Buffer {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn push(&mut self, glyph_id: u16, cluster: u32) -> Result<(), ShapeError> {
        if self.glyphs.len() >= MAX_BUFFER_GLYPHS {
            return Err(ShapeError::GlyphLimit {
                glyphs: self.glyphs.len(),
                limit: MAX_BUFFER_GLYPHS,
            });
        }
        self.glyphs.push(BufferGlyph { glyph_id, cluster });
        Ok(())
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.glyphs.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.glyphs.is_empty()
    }

    pub fn substitute(&mut self, index: usize, glyph_id: u16) -> Result<(), ShapeError> {
        let glyph = self.glyphs.get_mut(index).ok_or(ShapeError::InvalidLookup(
            "substitution index outside buffer",
        ))?;
        glyph.glyph_id = glyph_id;
        Ok(())
    }

    /// Replace `start` with a ligature glyph and remove the other component
    /// indices. Clusters merge to the minimum of all components. Ignored
    /// glyphs between components stay in the buffer.
    pub fn form_ligature(
        &mut self,
        start: usize,
        components: &[usize],
        glyph_id: u16,
    ) -> Result<(), ShapeError> {
        if components.is_empty() || components[0] != start {
            return Err(ShapeError::InvalidLookup(
                "ligature component list is invalid",
            ));
        }
        let cluster = components
            .iter()
            .filter_map(|index| self.glyphs.get(*index))
            .map(|glyph| glyph.cluster)
            .min()
            .ok_or(ShapeError::InvalidLookup(
                "ligature component outside buffer",
            ))?;
        self.substitute(start, glyph_id)?;
        if let Some(first) = self.glyphs.get_mut(start) {
            first.cluster = cluster;
        }
        for index in components.iter().skip(1).rev().copied() {
            if index <= start || index >= self.glyphs.len() {
                return Err(ShapeError::InvalidLookup(
                    "ligature component order is invalid",
                ));
            }
            self.glyphs.remove(index);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ligature_removes_components_and_merges_clusters() {
        let mut buffer = Buffer::new();
        buffer.push(1, 0).expect("push");
        buffer.push(2, 1).expect("push");
        buffer.push(3, 2).expect("push");
        buffer.form_ligature(0, &[0, 1, 2], 9).expect("ligature");
        assert_eq!(
            buffer.glyphs,
            [BufferGlyph {
                glyph_id: 9,
                cluster: 0
            }]
        );
    }

    #[test]
    fn skipped_glyphs_remain() {
        let mut buffer = Buffer::new();
        buffer.push(1, 0).expect("push");
        buffer.push(7, 1).expect("push");
        buffer.push(2, 2).expect("push");
        buffer.form_ligature(0, &[0, 2], 9).expect("ligature");
        assert_eq!(buffer.glyphs.len(), 2);
        assert_eq!(buffer.glyphs[0].glyph_id, 9);
        assert_eq!(buffer.glyphs[1].glyph_id, 7);
    }

    #[test]
    fn invalid_edits_are_errors() {
        let mut buffer = Buffer::new();
        buffer.push(1, 0).expect("push");
        assert!(buffer.substitute(2, 3).is_err());
        assert!(buffer.form_ligature(0, &[1], 2).is_err());
    }
}
