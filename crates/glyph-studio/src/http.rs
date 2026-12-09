//! Minimal HTTP/1.1 request parsing and response writing for the loopback
//! Studio server. One request per connection; no chunked transfer encoding.

use std::collections::BTreeMap;
use std::fmt;
use std::io::{Read, Write};

use crate::json::Json;

pub const MAX_HEADER_BYTES: usize = 64 * 1024;
pub const MAX_BODY_BYTES: usize = 2 * 1024 * 1024;
pub const MAX_HEADERS: usize = 100;
pub const MAX_PATH_BYTES: usize = 2_048;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    Get,
    Post,
}

#[derive(Clone, Debug)]
pub struct Request {
    pub method: Method,
    pub path: String,
    pub query: BTreeMap<String, String>,
    pub headers: BTreeMap<String, String>,
    pub body: Vec<u8>,
}

impl Request {
    #[must_use]
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.get(name).map(String::as_str)
    }

    #[must_use]
    pub fn query_param(&self, name: &str) -> Option<&str> {
        self.query.get(name).map(String::as_str)
    }

    pub fn json_body(&self) -> Result<Json, HttpError> {
        if self.body.len() > MAX_BODY_BYTES {
            return Err(HttpError::BodyTooLarge);
        }
        let text = std::str::from_utf8(&self.body)
            .map_err(|_| HttpError::MalformedRequest("request body is not valid UTF-8"))?;
        Json::parse(text)
            .map_err(|_| HttpError::MalformedRequest("request body is not valid JSON"))
    }

    #[must_use]
    pub fn content_type(&self) -> Option<&str> {
        self.header("content-type")
            .map(|value| value.split(';').next().unwrap_or("").trim())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HttpError {
    Io(String),
    MalformedRequest(&'static str),
    HeaderTooLarge,
    BodyTooLarge,
    UnsupportedTransferEncoding,
    UnsupportedMethod,
    UnsupportedVersion,
}

impl fmt::Display for HttpError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            HttpError::Io(message) => write!(f, "I/O error: {message}"),
            HttpError::MalformedRequest(message) => {
                write!(f, "malformed request: {message}")
            }
            HttpError::HeaderTooLarge => write!(f, "request headers are too large"),
            HttpError::BodyTooLarge => write!(f, "request body is too large"),
            HttpError::UnsupportedTransferEncoding => {
                write!(f, "chunked transfer encoding is not supported")
            }
            HttpError::UnsupportedMethod => write!(f, "only GET and POST are supported"),
            HttpError::UnsupportedVersion => {
                write!(f, "only HTTP/1.0 and HTTP/1.1 are supported")
            }
        }
    }
}

impl std::error::Error for HttpError {}

impl From<std::io::Error> for HttpError {
    fn from(value: std::io::Error) -> Self {
        HttpError::Io(value.to_string())
    }
}

/// Read one request from `reader`. The reader must have a read timeout set by
/// the caller; this function itself only enforces size bounds.
pub fn read_request<R: Read>(reader: &mut R) -> Result<Request, HttpError> {
    let mut buffer = Vec::with_capacity(4096);
    let mut chunk = [0u8; 4096];
    let header_end = loop {
        if let Some(position) = find_double_crlf(&buffer) {
            break position;
        }
        if buffer.len() >= MAX_HEADER_BYTES {
            return Err(HttpError::HeaderTooLarge);
        }
        let read = reader.read(&mut chunk).map_err(HttpError::from)?;
        if read == 0 {
            return Err(HttpError::MalformedRequest(
                "connection closed before headers",
            ));
        }
        buffer.extend_from_slice(&chunk[..read]);
    };
    if header_end > MAX_HEADER_BYTES {
        return Err(HttpError::HeaderTooLarge);
    }
    let head = &buffer[..header_end];
    let text = std::str::from_utf8(head)
        .map_err(|_| HttpError::MalformedRequest("headers are not valid UTF-8"))?;
    let mut lines = text.split("\r\n");
    let request_line = lines
        .next()
        .ok_or(HttpError::MalformedRequest("missing request line"))?;
    let mut parts = request_line.split(' ');
    let method = match parts
        .next()
        .ok_or(HttpError::MalformedRequest("missing method"))?
    {
        "GET" => Method::Get,
        "POST" => Method::Post,
        _ => return Err(HttpError::UnsupportedMethod),
    };
    let target = parts
        .next()
        .ok_or(HttpError::MalformedRequest("missing request target"))?;
    let version = parts
        .next()
        .ok_or(HttpError::MalformedRequest("missing HTTP version"))?;
    if parts.next().is_some() {
        return Err(HttpError::MalformedRequest("request line has extra fields"));
    }
    if version != "HTTP/1.1" && version != "HTTP/1.0" {
        return Err(HttpError::UnsupportedVersion);
    }
    if target.len() > MAX_PATH_BYTES {
        return Err(HttpError::MalformedRequest("request target is too long"));
    }
    let (path, query) = parse_target(target)?;

    let mut headers = BTreeMap::new();
    for line in lines {
        if line.is_empty() {
            continue;
        }
        if headers.len() >= MAX_HEADERS {
            return Err(HttpError::MalformedRequest("too many headers"));
        }
        let (name, value) = line
            .split_once(':')
            .ok_or(HttpError::MalformedRequest("header has no colon"))?;
        let name = name.trim().to_ascii_lowercase();
        if name.is_empty()
            || !name.bytes().all(|byte| {
                byte.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&byte)
            })
        {
            return Err(HttpError::MalformedRequest("invalid header name"));
        }
        let value = value.trim();
        if value.len() > 8_192
            || value
                .bytes()
                .any(|byte| byte == b'\r' || byte == b'\n' || byte == 0)
        {
            return Err(HttpError::MalformedRequest("invalid header value"));
        }
        if headers.insert(name, value.to_string()).is_some() {
            return Err(HttpError::MalformedRequest("duplicate header"));
        }
    }
    if let Some(encoding) = headers.get("transfer-encoding") {
        if !encoding.eq_ignore_ascii_case("identity") {
            return Err(HttpError::UnsupportedTransferEncoding);
        }
    }
    let content_length = match headers.get("content-length") {
        Some(value) => value
            .parse::<usize>()
            .map_err(|_| HttpError::MalformedRequest("invalid Content-Length"))?,
        None => 0,
    };
    if content_length > MAX_BODY_BYTES {
        return Err(HttpError::BodyTooLarge);
    }
    if method == Method::Get && content_length != 0 {
        return Err(HttpError::MalformedRequest(
            "GET requests cannot have a body",
        ));
    }
    let body_start = header_end + 4;
    let mut body = Vec::with_capacity(content_length);
    if buffer.len() > body_start {
        let available = &buffer[body_start..];
        let take = available.len().min(content_length);
        body.extend_from_slice(&available[..take]);
    }
    while body.len() < content_length {
        let remaining = content_length - body.len();
        let limit = remaining.min(chunk.len());
        let read = reader.read(&mut chunk[..limit]).map_err(HttpError::from)?;
        if read == 0 {
            return Err(HttpError::MalformedRequest("connection closed before body"));
        }
        body.extend_from_slice(&chunk[..read]);
    }
    Ok(Request {
        method,
        path,
        query,
        headers,
        body,
    })
}

fn find_double_crlf(buffer: &[u8]) -> Option<usize> {
    buffer.windows(4).position(|window| window == b"\r\n\r\n")
}

fn parse_target(target: &str) -> Result<(String, BTreeMap<String, String>), HttpError> {
    if !target.starts_with('/') {
        return Err(HttpError::MalformedRequest(
            "request target must be an absolute path",
        ));
    }
    let (raw_path, raw_query) = match target.split_once('?') {
        Some((path, query)) => (path, Some(query)),
        None => (target, None),
    };
    let path = percent_decode(raw_path, false)?;
    if path.contains("..") || path.contains('\\') || path.contains('\0') {
        return Err(HttpError::MalformedRequest("invalid path"));
    }
    let mut query = BTreeMap::new();
    if let Some(raw_query) = raw_query {
        for pair in raw_query.split('&') {
            if pair.is_empty() {
                continue;
            }
            let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
            let key = percent_decode(key, true)?;
            let value = percent_decode(value, true)?;
            if key.is_empty() || query.insert(key.clone(), value).is_some() {
                return Err(HttpError::MalformedRequest("invalid query"));
            }
        }
    }
    Ok((path, query))
}

fn percent_decode(input: &str, plus_as_space: bool) -> Result<String, HttpError> {
    let bytes = input.as_bytes();
    let mut output = Vec::with_capacity(bytes.len());
    let mut index = 0usize;
    while index < bytes.len() {
        match bytes[index] {
            b'%' => {
                if index + 2 >= bytes.len() {
                    return Err(HttpError::MalformedRequest("truncated percent escape"));
                }
                let high = hex_value(bytes[index + 1])
                    .ok_or(HttpError::MalformedRequest("invalid percent escape"))?;
                let low = hex_value(bytes[index + 2])
                    .ok_or(HttpError::MalformedRequest("invalid percent escape"))?;
                output.push((high << 4) | low);
                index += 3;
            }
            b'+' if plus_as_space => {
                output.push(b' ');
                index += 1;
            }
            byte => {
                output.push(byte);
                index += 1;
            }
        }
    }
    String::from_utf8(output)
        .map_err(|_| HttpError::MalformedRequest("invalid UTF-8 in URL"))
}

fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

#[derive(Clone, Debug)]
pub struct Response {
    pub status: u16,
    pub reason: &'static str,
    pub content_type: String,
    pub body: Vec<u8>,
    pub extra_headers: Vec<(String, String)>,
}

impl Response {
    #[must_use]
    pub fn new(
        status: u16,
        reason: &'static str,
        content_type: impl Into<String>,
        body: impl Into<Vec<u8>>,
    ) -> Self {
        Self {
            status,
            reason,
            content_type: content_type.into(),
            body: body.into(),
            extra_headers: Vec::new(),
        }
    }

    #[must_use]
    pub fn html(body: impl Into<Vec<u8>>) -> Self {
        Self::new(200, "OK", "text/html; charset=utf-8", body)
    }

    #[must_use]
    pub fn json(status: u16, reason: &'static str, value: &Json) -> Self {
        match value.to_string() {
            Ok(body) => Self::new(status, reason, "application/json; charset=utf-8", body),
            Err(_) => Self::new(
                500,
                "Internal Server Error",
                "application/json; charset=utf-8",
                r#"{"error":"failed to serialize response"}"#,
            ),
        }
    }

    #[must_use]
    pub fn error(status: u16, reason: &'static str, message: &str) -> Self {
        let value = Json::object([
            ("error".to_string(), Json::String(message.to_string())),
            ("status".to_string(), Json::Number(f64::from(status))),
        ]);
        Self::json(status, reason, &value)
    }

    pub fn write_to<W: Write>(&self, writer: &mut W) -> std::io::Result<()> {
        let mut head = String::with_capacity(256);
        head.push_str(&format!("HTTP/1.1 {} {}\r\n", self.status, self.reason));
        head.push_str(&format!("Content-Type: {}\r\n", self.content_type));
        head.push_str(&format!("Content-Length: {}\r\n", self.body.len()));
        head.push_str("Connection: close\r\n");
        head.push_str("Cache-Control: no-store\r\n");
        head.push_str("X-Content-Type-Options: nosniff\r\n");
        head.push_str("Referrer-Policy: no-referrer\r\n");
        head.push_str("X-Frame-Options: DENY\r\n");
        head.push_str(
            "Content-Security-Policy: default-src 'self'; script-src 'self'; style-src 'self'; \
             img-src 'self' data:; connect-src 'self'; object-src 'none'; base-uri 'none'; \
             frame-ancestors 'none'\r\n",
        );
        for (name, value) in &self.extra_headers {
            if name
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
                && !value.contains(['\r', '\n'])
            {
                head.push_str(&format!("{name}: {value}\r\n"));
            }
        }
        head.push_str("\r\n");
        writer.write_all(head.as_bytes())?;
        writer.write_all(&self.body)?;
        writer.flush()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(text: &str) -> Result<Request, HttpError> {
        let mut cursor = std::io::Cursor::new(text.as_bytes().to_vec());
        read_request(&mut cursor)
    }

    #[test]
    fn parses_get_request_with_query() {
        let req =
            request("GET /api/state?gid=3&name=a%20b HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n")
                .expect("request");
        assert_eq!(req.method, Method::Get);
        assert_eq!(req.path, "/api/state");
        assert_eq!(req.query_param("gid"), Some("3"));
        assert_eq!(req.query_param("name"), Some("a b"));
        assert_eq!(req.header("host"), Some("127.0.0.1"));
        assert!(req.body.is_empty());
    }

    #[test]
    fn parses_post_body_across_reads() {
        let req = request(
            "POST /api/glyph HTTP/1.1\r\nHost: localhost\r\nContent-Type: application/json\r\nContent-Length: 7\r\n\r\n{\"a\":1}",
        )
        .expect("request");
        assert_eq!(req.body, b"{\"a\":1}");
        assert!(req.json_body().is_ok());
    }

    #[test]
    fn rejects_chunked_and_oversized_bodies() {
        let chunked = request(
            "POST /x HTTP/1.1\r\nTransfer-Encoding: chunked\r\nContent-Length: 0\r\n\r\n",
        );
        assert_eq!(chunked.unwrap_err(), HttpError::UnsupportedTransferEncoding);
        let huge = format!(
            "POST /x HTTP/1.1\r\nContent-Length: {}\r\n\r\n",
            MAX_BODY_BYTES + 1
        );
        assert_eq!(request(&huge).unwrap_err(), HttpError::BodyTooLarge);
    }

    #[test]
    fn rejects_duplicate_headers_and_bad_targets() {
        assert!(request("GET / HTTP/1.1\r\nHost: a\r\nHost: b\r\n\r\n").is_err());
        assert!(request("GET /../etc HTTP/1.1\r\n\r\n").is_err());
        assert!(request("GET http://evil/ HTTP/1.1\r\n\r\n").is_err());
        assert!(request("GET /%zz HTTP/1.1\r\n\r\n").is_err());
        assert!(request("POST / HTTP/1.1\r\nContent-Length: 4\r\n\r\nabcd").is_ok());
        assert!(request("DELETE / HTTP/1.1\r\n\r\n").is_err());
    }

    #[test]
    fn response_writes_security_headers_and_body() {
        let response = Response::html("<p>hi</p>");
        let mut output = Vec::new();
        response.write_to(&mut output).expect("write");
        let text = String::from_utf8(output).expect("utf8");
        assert!(text.starts_with("HTTP/1.1 200 OK\r\n"));
        assert!(text.contains("Content-Length: 9\r\n"));
        assert!(text.contains("Content-Security-Policy:"));
        assert!(text.ends_with("\r\n\r\n<p>hi</p>"));
    }

    #[test]
    fn json_response_escapes_and_limits() {
        let value = Json::object([("x".into(), Json::string("a\nb"))]);
        let response = Response::json(200, "OK", &value);
        let mut output = Vec::new();
        response.write_to(&mut output).expect("write");
        let text = String::from_utf8(output).expect("utf8");
        assert!(text.contains(r#"{"x":"a\nb"}"#));
    }

    #[test]
    fn header_limits_are_enforced() {
        let long = format!("GET / HTTP/1.1\r\nX: {}\r\n\r\n", "a".repeat(70_000));
        assert!(request(&long).is_err());
    }
}
