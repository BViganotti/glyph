//! Glyph Studio: loopback HTTP/SSE server, JSON and embedded editor assets.

#![forbid(unsafe_code)]

pub mod demo;
pub mod assets;
pub mod http;
pub mod json;
pub mod project;
pub mod server;
pub mod token;

pub use http::{read_request, Request, Response};
pub use json::{Json, JsonError};
pub use project::{ApiFailure, Project};
pub use server::{open_browser, AppState, Studio};
pub use token::{constant_time_eq, random_token};
