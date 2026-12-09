//! Acceptance: SSE subscribers receive state events after mutations.

mod support;

use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::Duration;

use support::studio;

fn read_until(stream: &mut TcpStream, needle: &str, buffer: &mut String) -> bool {
    let mut chunk = [0u8; 2048];
    for _ in 0..40 {
        if buffer.contains(needle) {
            return true;
        }
        match stream.read(&mut chunk) {
            Ok(0) => return false,
            Ok(count) => {
                buffer.push_str(&String::from_utf8_lossy(&chunk[..count]));
                if buffer.contains(needle) {
                    return true;
                }
            }
            Err(_) => return false,
        }
    }
    false
}

fn event_revision(buffer: &str, event: &str) -> Option<i64> {
    let marker = format!("event: {event}\ndata: ");
    let start = buffer.find(&marker)? + marker.len();
    let end = buffer[start..].find('\n')? + start;
    let value = glyph_studio::Json::parse(&buffer[start..end]).ok()?;
    value.get("revision").and_then(glyph_studio::Json::as_i64)
}

#[test]
fn sse_hello_and_state_events_arrive_in_order() {
    let server = studio::start();
    let mut stream = TcpStream::connect(("127.0.0.1", server.port)).expect("connect");
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .expect("timeout");
    stream
        .write_all(
            format!(
                "GET /api/events?token={} HTTP/1.1\r\nHost: 127.0.0.1:{}\r\n\r\n",
                server.token, server.port
            )
            .as_bytes(),
        )
        .expect("write");
    let mut buffer = String::new();
    assert!(read_until(&mut stream, "event: hello", &mut buffer));
    assert!(read_until(&mut stream, "\n\n", &mut buffer));
    let hello_revision = event_revision(&buffer, "hello").expect("hello revision");

    let response = studio::request(
        &server,
        "POST",
        "/api/metrics",
        Some(r#"{"ascender":777}"#),
    );
    assert_eq!(response.status, 200);

    assert!(read_until(&mut stream, "event: state", &mut buffer));
    assert!(read_until(&mut stream, "\n\n", &mut buffer));
    let state_revision = event_revision(&buffer, "state").expect("state revision");
    assert!(state_revision >= hello_revision);
    assert_eq!(
        studio::request(&server, "GET", "/api/state", None)
            .json()
            .get("revision")
            .and_then(glyph_studio::Json::as_i64),
        Some(state_revision)
    );
}

#[test]
fn sse_requires_a_valid_token() {
    let server = studio::start();
    let response = studio::raw(
        &server,
        &format!(
            "GET /api/events?token=wrong HTTP/1.1\r\nHost: 127.0.0.1:{}\r\n\r\n",
            server.port
        ),
    );
    assert_eq!(response.status, 401);
}
