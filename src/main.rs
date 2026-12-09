use std::error::Error;

use glyph_studio::{open_browser, Studio};

fn main() {
    if let Err(error) = run() {
        eprintln!("glyph: {error}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), Box<dyn Error>> {
    let port = std::env::var("GLYPH_PORT")
        .ok()
        .and_then(|value| value.parse::<u16>().ok())
        .unwrap_or(0);
    let studio = Studio::bind(port)?;
    let url = studio.url();
    println!("Glyph Studio is running at {url}");
    if std::env::var("GLYPH_NO_OPEN").as_deref() != Ok("1") {
        if let Err(error) = open_browser(&url) {
            eprintln!("glyph: could not open a browser automatically: {error}");
            eprintln!("glyph: open the URL above manually.");
        }
    }
    studio.run()?;
    Ok(())
}
