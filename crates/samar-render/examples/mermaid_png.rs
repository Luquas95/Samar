//! Vykreslí všechny bloky ```mermaid z markdownu do PNG na černém pozadí (ruční kontrola vzhledu).
//!
//! Použití: `cargo run -p samar-render --example mermaid_png -- SOUBOR.md PREFIX [MĚŘÍTKO]`
//! Soubory se jmenují `PREFIX-<pořadí>-<typ>.png`.
#![allow(clippy::expect_used, reason = "ukázka pro ruční kontrolu")]

use resvg::tiny_skia::{IntSize, Pixmap};
use samar_render::mermaid::{self, Theme};

fn blocks(markdown: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut current: Option<String> = None;
    for line in markdown.lines() {
        match (&mut current, line.trim_start()) {
            (None, l) if l.starts_with("```mermaid") => current = Some(String::new()),
            (Some(body), l) if l.starts_with("```") => {
                out.push(std::mem::take(body));
                current = None;
            }
            (Some(body), _) => {
                body.push_str(line);
                body.push('\n');
            }
            _ => {}
        }
    }
    out
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let (Some(file), Some(prefix)) = (args.get(1), args.get(2)) else {
        eprintln!("použití: mermaid_png SOUBOR.md PREFIX [MĚŘÍTKO]");
        std::process::exit(2);
    };
    let scale: f32 = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(2.0);
    let text = std::fs::read_to_string(file).expect("soubor jde přečíst");
    let theme = Theme::amoled();
    let mut failed = 0;
    for (i, source) in blocks(&text).iter().enumerate() {
        let kind =
            mermaid::kind(source).map_or("neznamy".to_owned(), |k| format!("{k:?}").to_lowercase());
        match mermaid::render_image(source, &theme, scale) {
            Ok(image) => {
                let data: Vec<u8> = image
                    .rgba
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .flat_map(|p| {
                        let a = u16::from(p[3]);
                        let c = |v: u8| ((u16::from(v) * a) / 255) as u8;
                        [c(p[0]), c(p[1]), c(p[2]), 255]
                    })
                    .collect();
                let size = IntSize::from_wh(image.width, image.height).expect("rozměr");
                let png = Pixmap::from_vec(data, size)
                    .expect("pixmapa")
                    .encode_png()
                    .expect("png");
                let path = format!("{prefix}-{:03}-{kind}.png", i + 1);
                std::fs::write(&path, png).expect("zápis");
                println!("{path} {}x{}", image.width, image.height);
            }
            Err(e) => {
                failed += 1;
                println!("blok {} ({kind}): {e}", i + 1);
            }
        }
    }
    if failed > 0 {
        std::process::exit(1);
    }
}
