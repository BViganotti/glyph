//! Embedded Studio assets compiled into the binary.

pub const INDEX_HTML: &str = include_str!("../../../assets/index.html");
pub const APP_JS: &str = include_str!("../../../assets/app.js");
pub const STYLE_CSS: &str = include_str!("../../../assets/style.css");
pub const FAVICON_SVG: &str = include_str!("../../../assets/favicon.svg");

#[must_use]
pub fn index_with_token(token: &str) -> String {
    INDEX_HTML
        .replace("__GLYPH_TOKEN__", token)
        .replace("__GLYPH_TOKEN_JSON__", token)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn assets_are_embedded_and_tokenized() {
        assert!(INDEX_HTML.contains("__GLYPH_TOKEN__"));
        let html = index_with_token("deadbeef");
        assert!(html.contains("deadbeef"));
        assert!(!html.contains("__GLYPH_TOKEN__"));
        assert!(!APP_JS.is_empty());
        assert!(!STYLE_CSS.is_empty());
        assert!(FAVICON_SVG.starts_with("<svg"));
    }
}
