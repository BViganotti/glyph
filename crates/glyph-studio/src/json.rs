//! An original, bounded JSON parser and deterministic serializer.

use std::collections::BTreeMap;
use std::fmt;

pub const MAX_JSON_BYTES: usize = 8 * 1024 * 1024;
pub const MAX_JSON_DEPTH: usize = 64;
pub const MAX_JSON_STRING: usize = 1_048_576;
pub const MAX_JSON_ENTRIES: usize = 100_000;

#[derive(Clone, Debug, PartialEq)]
pub enum Json {
    Null,
    Bool(bool),
    Number(f64),
    String(String),
    Array(Vec<Json>),
    Object(BTreeMap<String, Json>),
}

impl Json {
    #[must_use]
    pub fn number(value: impl Into<f64>) -> Self {
        Json::Number(value.into())
    }

    #[must_use]
    pub fn string(value: impl Into<String>) -> Self {
        Json::String(value.into())
    }

    #[must_use]
    pub fn object(entries: impl IntoIterator<Item = (String, Json)>) -> Self {
        Json::Object(entries.into_iter().collect())
    }

    #[must_use]
    pub fn as_object(&self) -> Option<&BTreeMap<String, Json>> {
        match self {
            Json::Object(object) => Some(object),
            _ => None,
        }
    }

    #[must_use]
    pub fn as_array(&self) -> Option<&[Json]> {
        match self {
            Json::Array(array) => Some(array),
            _ => None,
        }
    }

    #[must_use]
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Json::String(value) => Some(value),
            _ => None,
        }
    }

    #[must_use]
    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Json::Number(value) => Some(*value),
            _ => None,
        }
    }

    #[must_use]
    pub fn as_i64(&self) -> Option<i64> {
        match self {
            Json::Number(value)
                if value.is_finite()
                    && value.fract() == 0.0
                    && *value >= i64::MIN as f64
                    && *value <= i64::MAX as f64 =>
            {
                Some(*value as i64)
            }
            _ => None,
        }
    }

    #[must_use]
    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Json::Bool(value) => Some(*value),
            _ => None,
        }
    }

    #[must_use]
    pub fn get(&self, key: &str) -> Option<&Json> {
        self.as_object().and_then(|object| object.get(key))
    }

    #[must_use]
    pub fn is_null(&self) -> bool {
        matches!(self, Json::Null)
    }

    pub fn parse(text: &str) -> Result<Json, JsonError> {
        if text.len() > MAX_JSON_BYTES {
            return Err(JsonError::LimitExceeded {
                what: "JSON bytes",
                limit: MAX_JSON_BYTES,
            });
        }
        let mut parser = Parser {
            bytes: text.as_bytes(),
            pos: 0,
        };
        parser.skip_whitespace();
        let value = parser.parse_value(0)?;
        parser.skip_whitespace();
        if parser.pos != parser.bytes.len() {
            return Err(JsonError::TrailingData { offset: parser.pos });
        }
        Ok(value)
    }

    pub fn to_string(&self) -> Result<String, JsonError> {
        let mut output = String::new();
        write_value(self, &mut output, 0)?;
        Ok(output)
    }

    pub fn to_pretty_string(&self) -> Result<String, JsonError> {
        let mut output = String::new();
        write_value_pretty(self, &mut output, 0)?;
        Ok(output)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum JsonError {
    UnexpectedEnd,
    UnexpectedByte { offset: usize, byte: u8 },
    InvalidNumber { offset: usize },
    InvalidEscape { offset: usize },
    InvalidUnicode { offset: usize },
    UnpairedSurrogate { offset: usize },
    DuplicateKey { offset: usize },
    DepthLimit { limit: usize },
    LimitExceeded { what: &'static str, limit: usize },
    TrailingData { offset: usize },
    NonFiniteNumber,
    InvalidUtf8,
}

impl fmt::Display for JsonError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            JsonError::UnexpectedEnd => write!(f, "unexpected end of JSON input"),
            JsonError::UnexpectedByte { offset, byte } => {
                write!(f, "unexpected byte 0x{byte:02x} at offset {offset}")
            }
            JsonError::InvalidNumber { offset } => {
                write!(f, "invalid number at offset {offset}")
            }
            JsonError::InvalidEscape { offset } => {
                write!(f, "invalid string escape at offset {offset}")
            }
            JsonError::InvalidUnicode { offset } => {
                write!(f, "invalid \\u escape at offset {offset}")
            }
            JsonError::UnpairedSurrogate { offset } => {
                write!(f, "unpaired UTF-16 surrogate at offset {offset}")
            }
            JsonError::DuplicateKey { offset } => {
                write!(f, "duplicate object key at offset {offset}")
            }
            JsonError::DepthLimit { limit } => {
                write!(f, "JSON nesting exceeds the limit of {limit}")
            }
            JsonError::LimitExceeded { what, limit } => {
                write!(f, "{what} exceeds the limit of {limit}")
            }
            JsonError::TrailingData { offset } => {
                write!(f, "trailing JSON data at offset {offset}")
            }
            JsonError::NonFiniteNumber => {
                write!(f, "JSON cannot represent a non-finite number")
            }
            JsonError::InvalidUtf8 => write!(f, "JSON input is not valid UTF-8"),
        }
    }
}

impl std::error::Error for JsonError {}

struct Parser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Parser<'a> {
    fn skip_whitespace(&mut self) {
        while let Some(byte) = self.bytes.get(self.pos) {
            if matches!(byte, b' ' | b'\t' | b'\n' | b'\r') {
                self.pos += 1;
            } else {
                break;
            }
        }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn take(&mut self) -> Result<u8, JsonError> {
        let byte = self.peek().ok_or(JsonError::UnexpectedEnd)?;
        self.pos += 1;
        Ok(byte)
    }

    fn parse_value(&mut self, depth: usize) -> Result<Json, JsonError> {
        if depth > MAX_JSON_DEPTH {
            return Err(JsonError::DepthLimit {
                limit: MAX_JSON_DEPTH,
            });
        }
        self.skip_whitespace();
        match self.peek().ok_or(JsonError::UnexpectedEnd)? {
            b'n' => {
                self.expect_literal(b"null")?;
                Ok(Json::Null)
            }
            b't' => {
                self.expect_literal(b"true")?;
                Ok(Json::Bool(true))
            }
            b'f' => {
                self.expect_literal(b"false")?;
                Ok(Json::Bool(false))
            }
            b'"' => Ok(Json::String(self.parse_string()?)),
            b'[' => self.parse_array(depth),
            b'{' => self.parse_object(depth),
            b'-' | b'0'..=b'9' => self.parse_number(),
            byte => Err(JsonError::UnexpectedByte {
                offset: self.pos,
                byte,
            }),
        }
    }

    fn expect_literal(&mut self, literal: &[u8]) -> Result<(), JsonError> {
        let end = self.pos + literal.len();
        if end > self.bytes.len() {
            return Err(JsonError::UnexpectedEnd);
        }
        if &self.bytes[self.pos..end] != literal {
            return Err(JsonError::UnexpectedByte {
                offset: self.pos,
                byte: self.bytes[self.pos],
            });
        }
        self.pos = end;
        Ok(())
    }

    fn parse_array(&mut self, depth: usize) -> Result<Json, JsonError> {
        self.pos += 1; // [
        let mut values = Vec::new();
        self.skip_whitespace();
        if self.peek() == Some(b']') {
            self.pos += 1;
            return Ok(Json::Array(values));
        }
        loop {
            if values.len() >= MAX_JSON_ENTRIES {
                return Err(JsonError::LimitExceeded {
                    what: "JSON array entries",
                    limit: MAX_JSON_ENTRIES,
                });
            }
            values.push(self.parse_value(depth + 1)?);
            self.skip_whitespace();
            match self.take()? {
                b',' => continue,
                b']' => break,
                byte => {
                    return Err(JsonError::UnexpectedByte {
                        offset: self.pos - 1,
                        byte,
                    })
                }
            }
        }
        Ok(Json::Array(values))
    }

    fn parse_object(&mut self, depth: usize) -> Result<Json, JsonError> {
        self.pos += 1; // {
        let mut object = BTreeMap::new();
        self.skip_whitespace();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            return Ok(Json::Object(object));
        }
        loop {
            if object.len() >= MAX_JSON_ENTRIES {
                return Err(JsonError::LimitExceeded {
                    what: "JSON object entries",
                    limit: MAX_JSON_ENTRIES,
                });
            }
            self.skip_whitespace();
            if self.peek() != Some(b'"') {
                return Err(JsonError::UnexpectedByte {
                    offset: self.pos,
                    byte: self.peek().unwrap_or(0),
                });
            }
            let key_offset = self.pos;
            let key = self.parse_string()?;
            self.skip_whitespace();
            if self.take()? != b':' {
                return Err(JsonError::UnexpectedByte {
                    offset: self.pos - 1,
                    byte: self.bytes[self.pos - 1],
                });
            }
            let value = self.parse_value(depth + 1)?;
            if object.insert(key, value).is_some() {
                return Err(JsonError::DuplicateKey { offset: key_offset });
            }
            self.skip_whitespace();
            match self.take()? {
                b',' => continue,
                b'}' => break,
                byte => {
                    return Err(JsonError::UnexpectedByte {
                        offset: self.pos - 1,
                        byte,
                    })
                }
            }
        }
        Ok(Json::Object(object))
    }

    fn parse_string(&mut self) -> Result<String, JsonError> {
        self.pos += 1; // opening quote
        let mut bytes = Vec::new();
        loop {
            let byte = self.take()?;
            match byte {
                b'"' => break,
                b'\\' => {
                    let escape = self.take()?;
                    match escape {
                        b'"' => bytes.push(b'"'),
                        b'\\' => bytes.push(b'\\'),
                        b'/' => bytes.push(b'/'),
                        b'b' => bytes.push(0x08),
                        b'f' => bytes.push(0x0c),
                        b'n' => bytes.push(b'\n'),
                        b'r' => bytes.push(b'\r'),
                        b't' => bytes.push(b'\t'),
                        b'u' => {
                            let start = self.pos;
                            let first = self.parse_hex4()?;
                            let scalar = if (0xd800..=0xdbff).contains(&first) {
                                if self.peek() != Some(b'\\')
                                    || self.bytes.get(self.pos + 1) != Some(&b'u')
                                {
                                    return Err(JsonError::UnpairedSurrogate {
                                        offset: start,
                                    });
                                }
                                self.pos += 2;
                                let second = self.parse_hex4()?;
                                if !(0xdc00..=0xdfff).contains(&second) {
                                    return Err(JsonError::UnpairedSurrogate {
                                        offset: start,
                                    });
                                }
                                0x1_0000
                                    + ((u32::from(first) - 0xd800) << 10)
                                    + (u32::from(second) - 0xdc00)
                            } else if (0xdc00..=0xdfff).contains(&first) {
                                return Err(JsonError::UnpairedSurrogate { offset: start });
                            } else {
                                u32::from(first)
                            };
                            let ch = char::from_u32(scalar)
                                .ok_or(JsonError::InvalidUnicode { offset: start })?;
                            let mut buffer = [0u8; 4];
                            bytes.extend_from_slice(ch.encode_utf8(&mut buffer).as_bytes());
                        }
                        _ => {
                            return Err(JsonError::InvalidEscape {
                                offset: self.pos - 1,
                            })
                        }
                    }
                }
                0x00..=0x1f => {
                    return Err(JsonError::UnexpectedByte {
                        offset: self.pos - 1,
                        byte,
                    })
                }
                _ => bytes.push(byte),
            }
            if bytes.len() > MAX_JSON_STRING {
                return Err(JsonError::LimitExceeded {
                    what: "JSON string bytes",
                    limit: MAX_JSON_STRING,
                });
            }
        }
        String::from_utf8(bytes).map_err(|_| JsonError::InvalidUtf8)
    }

    fn parse_hex4(&mut self) -> Result<u16, JsonError> {
        let start = self.pos;
        let end = start + 4;
        if end > self.bytes.len() {
            return Err(JsonError::UnexpectedEnd);
        }
        let mut value = 0u16;
        for byte in &self.bytes[start..end] {
            let digit = match byte {
                b'0'..=b'9' => u16::from(byte - b'0'),
                b'a'..=b'f' => u16::from(byte - b'a') + 10,
                b'A'..=b'F' => u16::from(byte - b'A') + 10,
                _ => return Err(JsonError::InvalidUnicode { offset: self.pos }),
            };
            value = (value << 4) | digit;
        }
        self.pos = end;
        Ok(value)
    }

    fn parse_number(&mut self) -> Result<Json, JsonError> {
        let start = self.pos;
        if self.peek() == Some(b'-') {
            self.pos += 1;
        }
        match self.peek() {
            Some(b'0') => {
                self.pos += 1;
                if matches!(self.peek(), Some(b'0'..=b'9')) {
                    return Err(JsonError::InvalidNumber { offset: start });
                }
            }
            Some(b'1'..=b'9') => {
                self.pos += 1;
                while matches!(self.peek(), Some(b'0'..=b'9')) {
                    self.pos += 1;
                }
            }
            _ => return Err(JsonError::InvalidNumber { offset: start }),
        }
        if self.peek() == Some(b'.') {
            self.pos += 1;
            if !matches!(self.peek(), Some(b'0'..=b'9')) {
                return Err(JsonError::InvalidNumber { offset: start });
            }
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            self.pos += 1;
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.pos += 1;
            }
            if !matches!(self.peek(), Some(b'0'..=b'9')) {
                return Err(JsonError::InvalidNumber { offset: start });
            }
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
        }
        let text = std::str::from_utf8(&self.bytes[start..self.pos])
            .map_err(|_| JsonError::InvalidNumber { offset: start })?;
        let value = text
            .parse::<f64>()
            .map_err(|_| JsonError::InvalidNumber { offset: start })?;
        if !value.is_finite() {
            return Err(JsonError::InvalidNumber { offset: start });
        }
        Ok(Json::Number(value))
    }
}

fn write_value(value: &Json, output: &mut String, depth: usize) -> Result<(), JsonError> {
    if depth > MAX_JSON_DEPTH {
        return Err(JsonError::DepthLimit {
            limit: MAX_JSON_DEPTH,
        });
    }
    match value {
        Json::Null => output.push_str("null"),
        Json::Bool(true) => output.push_str("true"),
        Json::Bool(false) => output.push_str("false"),
        Json::Number(number) => {
            if !number.is_finite() {
                return Err(JsonError::NonFiniteNumber);
            }
            if number.fract() == 0.0 && number.abs() < 1e16 {
                output.push_str(&format!("{}", *number as i64));
            } else {
                output.push_str(&format!("{number}"));
            }
        }
        Json::String(text) => write_string(text, output),
        Json::Array(values) => {
            output.push('[');
            for (index, value) in values.iter().enumerate() {
                if index > 0 {
                    output.push(',');
                }
                write_value(value, output, depth + 1)?;
            }
            output.push(']');
        }
        Json::Object(object) => {
            output.push('{');
            for (index, (key, value)) in object.iter().enumerate() {
                if index > 0 {
                    output.push(',');
                }
                write_string(key, output);
                output.push(':');
                write_value(value, output, depth + 1)?;
            }
            output.push('}');
        }
    }
    Ok(())
}

fn write_string(text: &str, output: &mut String) {
    output.push('"');
    for ch in text.chars() {
        match ch {
            '"' => output.push_str("\\\""),
            '\\' => output.push_str("\\\\"),
            '\n' => output.push_str("\\n"),
            '\r' => output.push_str("\\r"),
            '\t' => output.push_str("\\t"),
            '\u{08}' => output.push_str("\\b"),
            '\u{0c}' => output.push_str("\\f"),
            ch if (ch as u32) < 0x20 => {
                output.push_str(&format!("\\u{:04x}", ch as u32));
            }
            ch => output.push(ch),
        }
    }
    output.push('"');
}

fn write_value_pretty(
    value: &Json,
    output: &mut String,
    depth: usize,
) -> Result<(), JsonError> {
    if depth > MAX_JSON_DEPTH {
        return Err(JsonError::DepthLimit {
            limit: MAX_JSON_DEPTH,
        });
    }
    match value {
        Json::Array(values) if !values.is_empty() => {
            output.push('[');
            for (index, value) in values.iter().enumerate() {
                if index > 0 {
                    output.push(',');
                }
                output.push('\n');
                indent(output, depth + 1);
                write_value_pretty(value, output, depth + 1)?;
            }
            output.push('\n');
            indent(output, depth);
            output.push(']');
        }
        Json::Object(object) if !object.is_empty() => {
            output.push('{');
            for (index, (key, value)) in object.iter().enumerate() {
                if index > 0 {
                    output.push(',');
                }
                output.push('\n');
                indent(output, depth + 1);
                write_string(key, output);
                output.push_str(": ");
                write_value_pretty(value, output, depth + 1)?;
            }
            output.push('\n');
            indent(output, depth);
            output.push('}');
        }
        _ => write_value(value, output, depth)?,
    }
    Ok(())
}

fn indent(output: &mut String, depth: usize) {
    for _ in 0..depth {
        output.push_str("  ");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_writes_deterministically() {
        let text = r#"{"b":[1,2.5,true,null],"a":"héllo\u00e9\ud83d\ude00"}"#;
        let value = Json::parse(text).expect("parse");
        let encoded = value.to_string().expect("write");
        let reparsed = Json::parse(&encoded).expect("reparse");
        assert_eq!(value, reparsed);
        assert_eq!(encoded, r#"{"a":"hélloé😀","b":[1,2.5,true,null]}"#);
        assert_eq!(
            value.get("b").and_then(Json::as_array).map(<[Json]>::len),
            Some(4)
        );
    }

    #[test]
    fn pretty_output_is_parseable() {
        let value = Json::parse(r#"{"a":[1,{"b":2}],"c":null}"#).expect("parse");
        let pretty = value.to_pretty_string().expect("pretty");
        assert_eq!(Json::parse(&pretty).expect("reparse"), value);
        assert!(pretty.contains("\n  \"a\""));
    }

    #[test]
    fn numbers_are_validated() {
        assert_eq!(
            Json::parse("01").unwrap_err(),
            JsonError::InvalidNumber { offset: 0 }
        );
        assert_eq!(
            Json::parse("1.").unwrap_err(),
            JsonError::InvalidNumber { offset: 0 }
        );
        assert_eq!(
            Json::parse("1e").unwrap_err(),
            JsonError::InvalidNumber { offset: 0 }
        );
        assert!(Json::parse("1.5e3").is_ok());
        assert!(Json::parse("-0").is_ok());
        assert!(Json::parse("1e9999").is_err());
        assert!(Json::Number(1.5).to_string().is_ok());
        assert_eq!(Json::Number(1.0).to_string().expect("write"), "1");
    }

    #[test]
    fn strings_handle_escapes_and_surrogates() {
        assert_eq!(
            Json::parse(r#""a\nb\t\u0041""#).expect("parse").as_str(),
            Some("a\nb\tA")
        );
        assert_eq!(
            Json::parse(r#""\ud83d\ude00""#).expect("parse").as_str(),
            Some("😀")
        );
        assert!(matches!(
            Json::parse(r#""\ud83d""#),
            Err(JsonError::UnpairedSurrogate { .. })
        ));
        assert!(Json::parse("\"a\nb\"").is_err());
        assert!(Json::parse("\"\\x\"").is_err());
    }

    #[test]
    fn duplicate_keys_are_rejected() {
        assert!(matches!(
            Json::parse(r#"{"a":1,"a":2}"#),
            Err(JsonError::DuplicateKey { .. })
        ));
    }

    #[test]
    fn nesting_is_bounded() {
        let deep = "[".repeat(MAX_JSON_DEPTH + 2) + &"]".repeat(MAX_JSON_DEPTH + 2);
        assert!(matches!(
            Json::parse(&deep),
            Err(JsonError::DepthLimit { .. })
        ));
        let ok = "[".repeat(MAX_JSON_DEPTH) + &"]".repeat(MAX_JSON_DEPTH);
        assert!(Json::parse(&ok).is_ok());
    }

    #[test]
    fn trailing_data_is_rejected() {
        assert!(matches!(
            Json::parse("{} {}"),
            Err(JsonError::TrailingData { .. })
        ));
        assert!(Json::parse("").is_err());
    }

    #[test]
    fn object_accessors_work() {
        let value = Json::parse(r#"{"a":1,"b":true,"c":"x","d":[null]}"#).expect("parse");
        assert_eq!(value.get("a").and_then(Json::as_i64), Some(1));
        assert_eq!(value.get("b").and_then(Json::as_bool), Some(true));
        assert_eq!(value.get("c").and_then(Json::as_str), Some("x"));
        assert!(value.get("d").and_then(Json::as_array).is_some());
        assert!(value.get("missing").is_none());
    }

    #[test]
    fn escaping_round_trips_control_characters() {
        let value = Json::String("\u{0}\u{1}\"\\\n".into());
        let encoded = value.to_string().expect("write");
        assert_eq!(Json::parse(&encoded).expect("parse"), value);
    }

    #[test]
    fn non_finite_numbers_cannot_be_written() {
        assert_eq!(
            Json::Number(f64::NAN).to_string(),
            Err(JsonError::NonFiniteNumber)
        );
        assert_eq!(
            Json::Number(f64::INFINITY).to_string(),
            Err(JsonError::NonFiniteNumber)
        );
    }
}
