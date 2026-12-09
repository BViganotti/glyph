//! Glyph font: an original SFNT/OpenType subset parser and writer.
//!
//! The supported subset is documented in `docs/FONT_FORMAT.md`. Unsupported
//! structures are rejected with a diagnostic instead of being guessed.

#![forbid(unsafe_code)]

pub mod binary;
pub mod cmap;
pub mod error;
pub mod glyf;
pub mod gdef;
pub mod gpos;
pub mod gsub;
pub mod layout;
pub mod metrics;
pub mod name;
pub mod post;
pub mod sfnt;
pub mod var;

pub use cmap::Cmap;
pub use error::{FontError, MAX_FONT_BYTES};
pub use gdef::{parse_gdef, write_gdef, Gdef};
pub use gpos::{parse_gpos, write_gpos};
pub use gsub::{parse_gsub, write_gsub};
pub use layout::{ClassDef, FeatureRecord, LangSys, Layout, Lookup, LookupKind, ScriptRecord, ValueRecord};
pub use glyf::{parse_glyf, parse_loca, write_glyf, write_loca, GlyphPoints};
pub use name::NameTable;
pub use post::PostTable;
pub use metrics::{
    FontMetrics, HeadTable, HheaTable, Hmtx, MaxpTable, Os2Metrics, DEFAULT_CREATED,
    DEFAULT_REVISION,
};
pub use sfnt::{checksum, tag, tag_string, SfntFile, Tag, FLAVOR_OTTO, FLAVOR_TRUETYPE};
pub use var::{Axis, Delta, Fvar, Gvar, NamedInstance, TupleVariation, PHANTOM_POINTS};
