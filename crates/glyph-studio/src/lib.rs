//! Glyph Studio: loopback HTTP/SSE server, JSON and embedded editor assets.

#![forbid(unsafe_code)]

pub mod demo;
pub mod json;

pub use json::{Json, JsonError};
