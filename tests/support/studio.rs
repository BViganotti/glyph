//! Shared raw-HTTP test client for the loopback Studio.

#![allow(dead_code)]

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::thread;
use std::time::Duration;

pub struct TestServer {
    pub port: u16,
    pub token: String,
    pub base: String,
}

pub struct HttpResponse {
    pub status: u16,
    pub headers: BTreeMap<String, String>,
    pub body: Vec<u8>,
}

impl HttpResponse {
    pub fn json(&self) -> glyph_studio::Json {
        let text = std::str::from_utf8(&self.body).expect("json utf8");
        glyph_studio::Json::parse(text).expect("json response")
    }

    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.get(name).map(String::as_str)
    }
}

pub fn start() -> TestServer {
    let studio = glyph_studio::Studio::bind(0).expect("bind studio");
    let port = studio.port();
    let token = studio.token().to_string();
    let base = format!("http://127.0.0.1:{port}");
    thread::spawn(move || {
        let _ = studio.run();
    });
    TestServer { port, token, base }
}

pub fn raw(server: &TestServer, request: &str) -> HttpResponse {
    let mut stream = TcpStream::connect(("127.0.0.1", server.port)).expect("connect");
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .expect("timeout");
    stream.write_all(request.as_bytes()).expect("write");
    let mut response = Vec::new();
    let _ = stream.read_to_end(&mut response);
    parse_response(&response)
}

pub fn request(
    server: &TestServer,
    method: &str,
    path: &str,
    body: Option<&str>,
) -> HttpResponse {
    let body = body.unwrap_or("");
    let mut request = format!(
        "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nX-Glyph-Token: {}\r\nConnection: close\r\n",
        server.port, server.token
    );
    if !body.is_empty() {
        request.push_str("Content-Type: application/json\r\n");
    }
    request.push_str(&format!("Content-Length: {}\r\n\r\n{}", body.len(), body));
    raw(server, &request)
}

pub fn parse_response(data: &[u8]) -> HttpResponse {
    let split = data
        .windows(4)
        .position(|window| window == b"\r\n\r\n")
        .unwrap_or(data.len());
    let head = String::from_utf8_lossy(&data[..split]);
    let body = if split + 4 <= data.len() {
        data[split + 4..].to_vec()
    } else {
        Vec::new()
    };
    let mut lines = head.split("\r\n");
    let status_line = lines.next().unwrap_or("");
    let status = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|value| value.parse::<u16>().ok())
        .unwrap_or(0);
    let mut headers = BTreeMap::new();
    for line in lines {
        if let Some((name, value)) = line.split_once(':') {
            headers.insert(name.trim().to_ascii_lowercase(), value.trim().to_string());
        }
    }
    HttpResponse {
        status,
        headers,
        body,
    }
}
