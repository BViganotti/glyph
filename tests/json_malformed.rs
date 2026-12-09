//! Regression: 1,000 malformed JSON documents fail cleanly, never panic.

use std::panic::{catch_unwind, AssertUnwindSafe};

use glyph_studio::json::{Json, MAX_JSON_DEPTH};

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

const SEED: &str = r#"{"text":"fi AV To e\u0301","size":32.5,"lines":[1,2,null,true,false],"nested":{"axes":{"wght":700,"wdth":100}},"escaped":"line\nbreak\t\"quote\""}"#;

#[test]
fn one_thousand_malformed_json_documents_never_panic() {
    let mut rng = Rng(0x9e37_79b9_7f4a_7c15);
    let alphabet = b"{}[]\":,0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ \\u\n\t-+./";
    let mut rejected = 0usize;
    let mut accepted = 0usize;
    for case in 0..1_000usize {
        let mut data = match case % 8 {
            0 => {
                let cut = rng.below(SEED.len());
                SEED[..cut].as_bytes().to_vec()
            }
            1 => {
                let mut bytes = SEED.as_bytes().to_vec();
                for _ in 0..(1 + rng.below(10)) {
                    let index = rng.below(bytes.len());
                    bytes[index] = alphabet[rng.below(alphabet.len())];
                }
                bytes
            }
            2 => {
                let length = rng.below(512);
                (0..length)
                    .map(|_| alphabet[rng.below(alphabet.len())])
                    .collect()
            }
            3 => {
                let depth = MAX_JSON_DEPTH + 1 + rng.below(32);
                let mut bytes = "[".repeat(depth).into_bytes();
                bytes.extend(std::iter::repeat(b']').take(depth));
                bytes
            }
            4 => {
                let mut bytes = b"\"".to_vec();
                bytes.extend(std::iter::repeat(b'a').take(rng.below(4_096)));
                bytes.push(b'"');
                bytes
            }
            5 => {
                let numbers = [
                    "-", "01", "1.", "1e", "1e9999", "--1", "+1", "0x10", "1..2", "NaN",
                    "Infinity",
                ];
                numbers[rng.below(numbers.len())].as_bytes().to_vec()
            }
            6 => {
                let mut bytes = SEED.as_bytes().to_vec();
                let index = rng.below(bytes.len());
                let insert = alphabet[rng.below(alphabet.len())];
                bytes.insert(index, insert);
                bytes
            }
            _ => {
                let mut bytes = SEED.as_bytes().to_vec();
                bytes.truncate(rng.below(bytes.len()));
                for _ in 0..rng.below(32) {
                    bytes.push(alphabet[rng.below(alphabet.len())]);
                }
                bytes
            }
        };
        // Some mutations create invalid UTF-8, which the HTTP layer would reject
        // before JSON parsing. The parser API takes &str, so skip those.
        if std::str::from_utf8(&data).is_err() {
            data = String::from_utf8_lossy(&data).into_owned().into_bytes();
        }
        let text = std::str::from_utf8(&data).expect("utf8");
        let outcome = catch_unwind(AssertUnwindSafe(|| Json::parse(text)));
        match outcome {
            Err(_) => panic!("JSON parser panicked in case {case}"),
            Ok(Err(_)) => rejected += 1,
            Ok(Ok(value)) => {
                accepted += 1;
                let encoded = catch_unwind(AssertUnwindSafe(|| value.to_string()));
                assert!(encoded.is_ok(), "serializer panicked in case {case}");
                if let Ok(encoded) = encoded.expect("checked") {
                    assert!(
                        catch_unwind(AssertUnwindSafe(|| Json::parse(&encoded))).is_ok(),
                        "reparse panicked in case {case}"
                    );
                }
            }
        }
    }
    assert!(
        rejected >= 700,
        "expected most malformed JSON to be rejected, got {rejected}"
    );
    assert!(accepted > 0, "some mutations should remain valid JSON");
}

#[test]
fn explicit_json_edge_cases_never_panic() {
    let cases = [
        "",
        " ",
        "nul",
        "nullx",
        "true false",
        "{} {}",
        "[",
        "{",
        "{\"a\":}",
        "{\"a\":1,}",
        "[1,]",
        "\"\\uD800\"",
        "\"\\uDC00\"",
        "\"\\uD800\\uD800\"",
        "\"\\u0000\"",
        "{\"a\":1,\"a\":2}",
        "1e309",
        "-1e309",
    ];
    for case in cases {
        assert!(
            catch_unwind(AssertUnwindSafe(|| Json::parse(case))).is_ok(),
            "panicked on {case:?}"
        );
    }
}
