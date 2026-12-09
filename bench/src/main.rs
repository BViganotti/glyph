//! Honest, dependency-free benchmarks over the real demo font and engines.
//! Run with `cargo run --release -p glyph-bench`.

use std::hint::black_box;
use std::time::{Duration, Instant};

use glyph_font::Font;
use glyph_layout::{layout_text, Alignment, LayoutOptions};
use glyph_shape::{shape_text, ShapeOptions};

struct Measurement {
    name: &'static str,
    iterations: u64,
    ns_per_op: f64,
    ops_per_second: f64,
}

fn measure(
    name: &'static str,
    iterations: u64,
    mut operation: impl FnMut() -> usize,
) -> Measurement {
    // Warm up caches and branch predictors without polluting the measurement.
    for _ in 0..(iterations / 20).max(1) {
        black_box(operation());
    }
    let start = Instant::now();
    let mut checksum = 0usize;
    for _ in 0..iterations {
        checksum = checksum.wrapping_add(operation());
    }
    black_box(checksum);
    let elapsed = start.elapsed();
    let seconds = elapsed.as_secs_f64();
    let ns_per_op = if iterations > 0 {
        seconds * 1e9 / iterations as f64
    } else {
        0.0
    };
    Measurement {
        name,
        iterations,
        ns_per_op,
        ops_per_second: if seconds > 0.0 {
            iterations as f64 / seconds
        } else {
            0.0
        },
    }
}

fn main() {
    eprintln!("building the demo font…");
    let font = glyph_studio::demo::demo_font().expect("demo font");
    let bytes = font.to_bytes().expect("demo export");
    eprintln!(
        "demo: {} glyphs, {} bytes, {} axes, {} GSUB lookups, {} GPOS lookups",
        font.glyphs.len(),
        bytes.len(),
        font.fvar.axes.len(),
        font.gsub.lookups.len(),
        font.gpos.lookups.len()
    );
    let text =
        "Glyph Studio shapes type with its own GSUB and GPOS engine. fi fl AV To office.";
    let long_text = text.repeat(4);
    let shape_options = ShapeOptions::default();
    let layout_options = LayoutOptions {
        max_width: 760.0,
        font_size: 32.0,
        line_height: 1.2,
        align: Alignment::Left,
        shape: ShapeOptions::default(),
        max_lines: 2_000,
    };
    let outline = font
        .glyphs
        .iter()
        .max_by_key(|glyph| glyph.contours.len())
        .cloned()
        .unwrap_or_else(|| glyph_font::Glyph::new("empty", 0));

    let mut measurements = Vec::new();
    measurements.push(measure("font.write", 120, || {
        font.to_bytes().map(|bytes| bytes.len()).unwrap_or(0)
    }));
    measurements.push(measure("font.parse", 120, || {
        Font::parse(&bytes)
            .map(|font| font.glyphs.len())
            .unwrap_or(0)
    }));
    measurements.push(measure("font.roundtrip", 80, || {
        let parsed = Font::parse(&bytes).expect("parse");
        parsed.to_bytes().map(|bytes| bytes.len()).unwrap_or(0)
    }));
    measurements.push(measure("shape.short", 10_000, || {
        shape_text(&font, text, &shape_options)
            .map(|run| run.glyph_count())
            .unwrap_or(0)
    }));
    measurements.push(measure("shape.long", 1_000, || {
        shape_text(&font, &long_text, &shape_options)
            .map(|run| run.glyph_count())
            .unwrap_or(0)
    }));
    measurements.push(measure("layout.wrap", 1_000, || {
        layout_text(&font, &long_text, &layout_options)
            .map(|layout| layout.glyph_count())
            .unwrap_or(0)
    }));
    measurements.push(measure("geometry.outline", 2_000, || {
        let mut points = 0usize;
        let mut area = 0.0;
        for contour in &outline.contours {
            area += contour.signed_area();
            points += contour
                .flatten(0.25, 65_536)
                .map(|path| path.len())
                .unwrap_or(0);
            black_box(contour.bounds());
        }
        black_box(area);
        points
    }));

    println!();
    println!("| benchmark | iterations | ns/op | ops/sec |");
    println!("|---|---:|---:|---:|");
    for measurement in &measurements {
        println!(
            "| {} | {} | {:.0} | {:.0} |",
            measurement.name,
            measurement.iterations,
            measurement.ns_per_op,
            measurement.ops_per_second
        );
    }
    println!();
    println!(
        "Environment: {} on {}",
        rustc_version(),
        std::env::consts::OS
    );
    println!(
        "Elapsed total: {:?}",
        measurements
            .iter()
            .map(|measurement| {
                Duration::from_secs_f64(
                    measurement.ns_per_op * measurement.iterations as f64 / 1e9,
                )
            })
            .sum::<Duration>()
    );
}

fn rustc_version() -> String {
    std::process::Command::new("rustc")
        .arg("--version")
        .output()
        .ok()
        .and_then(|output| String::from_utf8(output.stdout).ok())
        .map(|text| text.trim().to_string())
        .unwrap_or_else(|| "rustc (version unavailable)".to_string())
}
