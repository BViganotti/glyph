//! Export the authored demo font and a human-readable shaping sample.
//! Run with: `cargo run --release --example export_demo`.

use std::error::Error;
use std::fs;
use std::path::PathBuf;

use glyph_font::Font;
use glyph_shape::{shape_text, ShapeOptions};

fn main() -> Result<(), Box<dyn Error>> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let examples = root.join("examples");
    fs::create_dir_all(&examples)?;

    let font = glyph_studio::demo::demo_font()?;
    let bytes = font.to_bytes()?;
    let parsed = Font::parse(&bytes)?;
    parsed.validate()?;
    let font_path = examples.join("glyph-sans.ttf");
    fs::write(&font_path, &bytes)?;

    let sample_text = "Glyph Studio fi AV To e\u{0301}";
    let run = shape_text(&font, sample_text, &ShapeOptions::default())?;
    let mut lines = Vec::new();
    lines.push("Glyph Sans shaping sample".to_string());
    lines.push(String::new());
    lines.push(format!("text: {sample_text}"));
    lines.push(format!("script: {}", String::from_utf8_lossy(&run.script)));
    lines.push(format!("glyphs: {}", run.glyph_count()));
    lines.push(format!("width: {}", run.width()));
    lines.push(String::new());
    lines.push(format!(
        "{:<4} {:<6} {:<20} {:<8} {:<8}",
        "gid", "glyph", "name", "cluster", "advance"
    ));
    for glyph in &run.glyphs {
        let name = font
            .glyph(glyph.glyph_id)
            .map(|glyph| glyph.name.as_str())
            .unwrap_or("?");
        lines.push(format!(
            "{:<4} {:<6} {:<20} {:<8} {:<8}",
            glyph.glyph_id, glyph.glyph_id, name, glyph.cluster, glyph.x_advance
        ));
    }
    fs::write(examples.join("shaping-sample.txt"), lines.join("\n") + "\n")?;

    let state = glyph_studio::Project::new()?.state_json();
    fs::write(
        examples.join("glyph-sans-project.json"),
        state.to_pretty_string()? + "\n",
    )?;

    println!(
        "wrote {} ({} bytes, {} glyphs) and shaping/project samples to {}",
        font_path.display(),
        bytes.len(),
        font.glyphs.len(),
        examples.display()
    );
    Ok(())
}
