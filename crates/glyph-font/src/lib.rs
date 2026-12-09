//! Glyph font: an original SFNT/OpenType subset parser and writer.
//!
//! The supported subset is documented in `docs/FONT_FORMAT.md`. Unsupported
//! structures are rejected with a diagnostic instead of being guessed.

#![forbid(unsafe_code)]

pub mod binary;
pub mod cmap;
pub mod error;
pub mod font;
pub mod glyf;
pub mod gdef;
pub mod gpos;
pub mod gsub;
pub mod kern;
pub mod layout;
pub mod metrics;
pub mod name;
pub mod post;
pub mod sfnt;
pub mod var;

pub use cmap::Cmap;
pub use error::{
    FontError, MAX_FONT_BYTES, MAX_GLYPHS, MAX_NAME_LENGTH,
};
pub use font::{parse_font, write_font, Font, Glyph, OUTLINE_TOLERANCE};
pub use gdef::{parse_gdef, write_gdef, Gdef};
pub use gpos::{parse_gpos, write_gpos};
pub use gsub::{parse_gsub, write_gsub};
pub use kern::Kerning;
pub use layout::{
    Anchor, BaseRecord, ClassDef, FeatureRecord, LangSys, Layout, Ligature, Lookup, LookupKind,
    MarkBase, MarkRecord, PairAdjustment, PairEntry, ScriptRecord, ValueRecord,
    GDEF_CLASS_BASE, GDEF_CLASS_COMPONENT, GDEF_CLASS_LIGATURE, GDEF_CLASS_MARK,
    LOOKUP_FLAG_IGNORE_BASE, LOOKUP_FLAG_IGNORE_LIGATURES, LOOKUP_FLAG_IGNORE_MARKS,
    LOOKUP_FLAG_MARK_ATTACHMENT_TYPE_MASK, LOOKUP_FLAG_RIGHT_TO_LEFT,
    LOOKUP_FLAG_USE_MARK_FILTERING_SET,
};
pub use glyf::{parse_glyf, parse_loca, write_glyf, write_loca, GlyphPoints};
pub use name::NameTable;
pub use post::PostTable;
pub use metrics::{
    FontMetrics, HeadTable, HheaTable, Hmtx, MaxpTable, Os2Metrics, DEFAULT_CREATED,
    DEFAULT_REVISION,
};
pub use sfnt::{checksum, tag, tag_string, SfntFile, Tag, FLAVOR_OTTO, FLAVOR_TRUETYPE};
pub use var::{Axis, Delta, Fvar, Gvar, NamedInstance, TupleVariation, PHANTOM_POINTS};
