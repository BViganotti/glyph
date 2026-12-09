//! Regression: 1,000 malformed HTTP requests fail cleanly, never panic.

use std::io::Cursor;
use std::panic::{catch_unwind, AssertUnwindSafe};

use glyph_studio::http::{read_request, MAX_BODY_BYTES, MAX_HEADER_BYTES};

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    fn below(&mut self, limit: usize) -> usize {
        if limit == 0 {
            0
        } else {
            (self.next() % limit as u64) as usize
        }
    }
}

const SEED: &str = "POST /api/shape?token=abc HTTP/1.1\r\nHost: 127.0.0.1:7178\r\nContent-Type: application/json\r\nX-Glyph-Token: abc\r\nContent-Length: 17\r\n\r\n{\"text\":\"fi AV\"}";

#[test]
fn one_thousand_malformed_http_requests_never_panic() {
    let mut rng = Rng(0x1234_5678_9abc_def1);
    let alphabet = b"GETPOST /?&=:%abcHTTP/1.1\r\nHost: 127.0.0.1Content-Length: 999\r\n\x00\xff{}[]\"";
    let mut rejected = 0usize;
    let mut accepted = 0usize;
    for case in 0..1_000usize {
        let data = match case % 8 {
            0 => {
                let cut = rng.below(SEED.len());
                SEED.as_bytes()[..cut].to_vec()
            }
            1 => {
                let mut bytes = SEED.as_bytes().to_vec();
                for _ in 0..(1 + rng.below(8)) {
                    let index = rng.below(bytes.len());
                    bytes[index] = alphabet[rng.below(alphabet.len())];
                }
                bytes
            }
            2 => {
                let length = rng.below(1_024);
                (0..length)
                    .map(|_| alphabet[rng.below(alphabet.len())])
                    .collect()
            }
            3 => {
                format!(
                    "GET / HTTP/1.1\r\nHost: 127.0.0.1\r\nX: {}\r\n\r\n",
                    "a".repeat(MAX_HEADER_BYTES + 1)
                )
                .into_bytes()
            }
            4 => {
                format!(
                    "POST / HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Length: {}\r\n\r\n",
                    MAX_BODY_BYTES + 1
                )
                .into_bytes()
            }
            5 => {
                let mut bytes = SEED.as_bytes().to_vec();
                let index = rng.below(bytes.len());
                bytes.insert(index, alphabet[rng.below(alphabet.len())]);
                bytes
            }
            6 => {
                let mut bytes = SEED.as_bytes().to_vec();
                bytes.truncate(rng.below(bytes.len()));
                bytes
            }
            _ => {
                let mut bytes = SEED.as_bytes().to_vec();
                let index = rng.below(bytes.len());
                let length = rng.below((bytes.len() - index).min(32));
                for byte in &mut bytes[index..index + length] {
                    *byte = alphabet[rng.below(alphabet.len())];
                }
                bytes
            }
        };
        let outcome = catch_unwind(AssertUnwindSafe(|| {
            let mut cursor = Cursor::new(&data);
            read_request(&mut cursor)
        }));
        match outcome {
            Err(_) => panic!("HTTP parser panicked in case {case}"),
            Ok(Err(_)) => rejected += 1,
            Ok(Ok(request)) => {
                accepted += 1;
                assert!(request.path.starts_with('/'));
            }
        }
    }
    assert!(
        rejected >= 800,
        "expected most malformed requests to be rejected, got {rejected}"
    );
    assert!(accepted > 0, "some mutations remain valid requests");
}

#[test]
fn explicit_http_edge_cases_are_errors() {
    let cases = [
        "",
        "GET",
        "GET / HTTP/9.9\r\n\r\n",
        "PUT / HTTP/1.1\r\nHost: x\r\n\r\n",
        "POST / HTTP/1.1\r\nHost: x\r\nTransfer-Encoding: chunked\r\n\r\n",
        "POST / HTTP/1.1\r\nHost: x\r\nContent-Length: nope\r\n\r\n",
        "POST / HTTP/1.1\r\nHost: x\r\nContent-Length: 99\r\n\r\nshort",
        "GET / HTTP/1.1\r\nHost: a\r\nHost: b\r\n\r\n",
        "GET /%zz HTTP/1.1\r\n\r\n",
        "GET /../etc HTTP/1.1\r\n\r\n",
        "GET http://example.com/ HTTP/1.1\r\n\r\n",
        "GET / HTTP/1.1\r\nBad Header\r\n\r\n",
    ];
    for case in cases {
        let outcome = catch_unwind(AssertUnwindSafe(|| {
            let mut cursor = Cursor::new(case.as_bytes());
            read_request(&mut cursor)
        }));
        assert!(outcome.is_ok(), "panicked on {case:?}");
        assert!(outcome.expect("checked").is_err(), "accepted {case:?}");
    }
}

#[test]
fn valid_request_with_zero_body_parses() {
    let mut cursor = Cursor::new(b"GET /api/state?gid=1 HTTP/1.1\r\nHost: 127.0.0.1\r\nX-Glyph-Token: t\r\n\r\n");
    let request = read_request(&mut cursor).expect("request");
    assert_eq!(request.path, "/api/state");
    assert_eq!(request.query_param("gid"), Some("1"));
}
