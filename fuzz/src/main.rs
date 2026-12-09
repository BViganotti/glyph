//! Deterministic mutation fuzzer for Glyph's font, JSON and HTTP parsers.
//!
//! Usage:
//!   cargo run --release -p glyph-fuzz -- --iterations 10000
//!   cargo run --release -p glyph-fuzz -- --mode fonts --iterations 2500
//!
//! A panic is caught at each case boundary, the input is written to
//! `fuzz-repro-<mode>-<case>.bin`, and the process exits non-zero.

use std::io::Cursor;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::PathBuf;

use glyph_font::Font;
use glyph_studio::http::read_request;
use glyph_studio::json::Json;

const MAX_ITERATIONS: usize = 1_000_000;

struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        Self(if seed == 0 {
            0x9e37_79b9_7f4a_7c15
        } else {
            seed
        })
    }

    fn next(&mut self) -> u64 {
        let mut value = self.0;
        value ^= value >> 12;
        value ^= value << 25;
        value ^= value >> 27;
        self.0 = value;
        value.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    fn below(&mut self, limit: usize) -> usize {
        if limit == 0 {
            0
        } else {
            (self.next() % limit as u64) as usize
        }
    }

    fn byte(&mut self) -> u8 {
        (self.next() >> 24) as u8
    }
}

fn main() {
    let mut mode = "all".to_string();
    let mut iterations = 5_000usize;
    let mut seed = 0x9e37_79b9_7f4a_7c15u64;
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut index = 0usize;
    while index < args.len() {
        match args[index].as_str() {
            "--iterations" => {
                if let Some(value) =
                    args.get(index + 1).and_then(|value| value.parse().ok())
                {
                    iterations = value;
                    index += 1;
                }
            }
            "--mode" => {
                if let Some(value) = args.get(index + 1) {
                    mode = value.clone();
                    index += 1;
                }
            }
            "--seed" => {
                if let Some(value) =
                    args.get(index + 1).and_then(|value| value.parse().ok())
                {
                    seed = value;
                    index += 1;
                }
            }
            other => {
                eprintln!("unknown argument: {other}");
                std::process::exit(2);
            }
        }
        index += 1;
    }
    let iterations = iterations.min(MAX_ITERATIONS);
    let mut rng = Rng::new(seed);
    let mut failures = 0usize;
    let mut rejected = 0usize;
    let mut accepted = 0usize;

    if mode == "all" || mode == "fonts" {
        let font = glyph_studio::demo::demo_font().expect("demo font");
        let base = font.to_bytes().expect("demo export");
        eprintln!(
            "fonts: {} bytes, {} glyphs, {} iterations",
            base.len(),
            font.glyphs.len(),
            iterations
        );
        for case in 0..iterations {
            let data = mutate_font(&base, &mut rng);
            let outcome = catch_unwind(AssertUnwindSafe(|| Font::parse(&data)));
            match outcome {
                Err(_) => {
                    failures += 1;
                    save_repro("fonts", case, &data);
                    eprintln!("PANIC in font case {case}; seed {seed}");
                }
                Ok(Err(_)) => rejected += 1,
                Ok(Ok(parsed)) => {
                    accepted += 1;
                    if parsed.validate().is_err() {
                        failures += 1;
                        save_repro("fonts", case, &data);
                    }
                }
            }
        }
    }

    if mode == "all" || mode == "json" {
        let seed_json = br#"{"text":"fi AV To","size":32,"features":["liga","kern"],"variations":{"wght":700},"nested":[1,2.5,true,null,"\u00e9"]}"#;
        for case in 0..iterations {
            let data = mutate_bytes(seed_json, &mut rng, 4096);
            if let Ok(text) = std::str::from_utf8(&data) {
                let outcome = catch_unwind(AssertUnwindSafe(|| Json::parse(text)));
                match outcome {
                    Err(_) => {
                        failures += 1;
                        save_repro("json", case, &data);
                        eprintln!("PANIC in JSON case {case}; seed {seed}");
                    }
                    Ok(Err(_)) => rejected += 1,
                    Ok(Ok(value)) => {
                        accepted += 1;
                        let _ = catch_unwind(AssertUnwindSafe(|| value.to_string()));
                    }
                }
            }
        }
    }

    if mode == "all" || mode == "http" {
        let seed_request = b"POST /api/shape HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Type: application/json\r\nContent-Length: 2\r\n\r\n{}";
        for case in 0..iterations {
            let data = mutate_bytes(seed_request, &mut rng, 8192);
            let outcome = catch_unwind(AssertUnwindSafe(|| {
                let mut cursor = Cursor::new(&data);
                let _ = read_request(&mut cursor);
            }));
            match outcome {
                Err(_) => {
                    failures += 1;
                    save_repro("http", case, &data);
                    eprintln!("PANIC in HTTP case {case}; seed {seed}");
                }
                Ok(()) => accepted += 1,
            }
        }
    }

    println!(
        "fuzz mode={mode} iterations={iterations} accepted={accepted} rejected={rejected} failures={failures}"
    );
    if failures > 0 {
        std::process::exit(1);
    }
}

fn mutate_font(base: &[u8], rng: &mut Rng) -> Vec<u8> {
    let mut data = base.to_vec();
    match rng.below(8) {
        0 => {
            let cut = rng.below(data.len());
            data.truncate(cut);
        }
        1 => {
            let count = 1 + rng.below(12);
            for _ in 0..count {
                let position = rng.below(data.len());
                data[position] ^= 1 << rng.below(8);
            }
        }
        2 => {
            let position = rng.below(data.len().saturating_sub(4));
            let value = if rng.below(2) == 0 { 0u32 } else { u32::MAX };
            data[position..position + 4].copy_from_slice(&value.to_be_bytes());
        }
        3 => {
            // Header/table count.
            if data.len() >= 6 {
                let value = if rng.below(2) == 0 { 0u16 } else { 0xffffu16 };
                data[4..6].copy_from_slice(&value.to_be_bytes());
            }
        }
        4 => {
            let position = rng.below(data.len());
            let run = (1 + rng.below(16)).min(data.len() - position);
            for byte in &mut data[position..position + run] {
                *byte = rng.byte();
            }
        }
        5 => {
            // Duplicate bytes from one region into another.
            let source = rng.below(data.len());
            let length = (1 + rng.below(32)).min(data.len() - source);
            let target = rng.below(data.len() - length);
            let copy = data[source..source + length].to_vec();
            data[target..target + length].copy_from_slice(&copy);
        }
        6 => {
            // Large random rewriting of the first pages.
            let limit = data.len().min(4096);
            for _ in 0..(1 + rng.below(64)) {
                let position = rng.below(limit);
                data[position] = rng.byte();
            }
        }
        _ => {
            data.resize(data.len() + rng.below(64), 0);
        }
    }
    data
}

fn mutate_bytes(base: &[u8], rng: &mut Rng, max: usize) -> Vec<u8> {
    match rng.below(5) {
        0 => {
            let alphabet = b"{}[]\":,0123456789abcdefghijklmnopqrstuvwxyz \\u\n\t-+.";
            let length = rng.below(max.min(4096));
            let mut data = Vec::with_capacity(length);
            for _ in 0..length {
                data.push(alphabet[rng.below(alphabet.len())]);
            }
            data
        }
        1 => {
            let mut data = base.to_vec();
            for _ in 0..(1 + rng.below(16)) {
                if data.is_empty() {
                    break;
                }
                let position = rng.below(data.len());
                data[position] = rng.byte();
            }
            data
        }
        2 => {
            let cut = rng.below(base.len());
            base[..cut].to_vec()
        }
        3 => {
            let mut data = base.to_vec();
            let position = rng.below(data.len());
            let length = rng.below((data.len() - position).min(64));
            for byte in &mut data[position..position + length] {
                *byte = rng.byte();
            }
            data
        }
        _ => {
            let mut data = base.to_vec();
            data.truncate(rng.below(data.len()));
            data.extend(std::iter::repeat_n(rng.byte(), rng.below(32)));
            data
        }
    }
}

fn save_repro(mode: &str, case: usize, data: &[u8]) {
    let mut path = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    path.push("..");
    path.push(format!("fuzz-repro-{mode}-{case}.bin"));
    let _ = std::fs::write(path, data);
}
