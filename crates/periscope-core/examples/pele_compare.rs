//! Draws the Mermaid files of a folder with merman and with Pele, side by
//! side, into PNGs, and prints the time each took.
//! `cargo run -p periscope-core --release --example pele_compare -- IN OUT`

use std::time::Instant;

use periscope_core::{mermaid, pele};
use resvg::{tiny_skia, usvg};

const LIGHT: &[(&str, &str)] = &[
    ("--pele-bg", "#ffffff"),
    ("--pele-fg", "#1b2230"),
    ("--pele-muted", "#5d6779"),
    ("--pele-line", "#5d6779"),
    ("--pele-surface", "#f6f7f9"),
    ("--pele-surface-alt", "#e6edfb"),
    ("--pele-border", "#c3cad6"),
    ("--pele-accent", "#2f5fd0"),
    ("--pele-font", "Helvetica, Hiragino Sans, sans-serif"),
];
const DARK: &[(&str, &str)] = &[
    ("--pele-bg", "#1a1f28"),
    ("--pele-fg", "#e3e7ee"),
    ("--pele-muted", "#9aa4b5"),
    ("--pele-line", "#9aa4b5"),
    ("--pele-surface", "#222833"),
    ("--pele-surface-alt", "#222d45"),
    ("--pele-border", "#3a4352"),
    ("--pele-accent", "#7ea2ff"),
    ("--pele-font", "Helvetica, Hiragino Sans, sans-serif"),
];

fn pixmap(svg: &str, db: &std::sync::Arc<usvg::fontdb::Database>, bg: u32) -> tiny_skia::Pixmap {
    let opt = usvg::Options {
        fontdb: db.clone(),
        ..Default::default()
    };
    let tree = usvg::Tree::from_str(svg, &opt).expect("parse");
    let size = tree.size().to_int_size().scale_by(2.0).unwrap();
    let pad = 24;
    let mut pm = tiny_skia::Pixmap::new(size.width() + pad * 2, size.height() + pad * 2).unwrap();
    pm.fill(tiny_skia::Color::from_rgba8(
        (bg >> 16) as u8,
        (bg >> 8) as u8,
        bg as u8,
        255,
    ));
    resvg::render(
        &tree,
        tiny_skia::Transform::from_scale(2.0, 2.0).post_translate(pad as f32, pad as f32),
        &mut pm.as_mut(),
    );
    pm
}

fn side_by_side(parts: &[tiny_skia::Pixmap]) -> tiny_skia::Pixmap {
    let w = parts.iter().map(|p| p.width()).sum::<u32>() + 8 * (parts.len() as u32 - 1);
    let h = parts.iter().map(|p| p.height()).max().unwrap();
    let mut out = tiny_skia::Pixmap::new(w, h).unwrap();
    out.fill(tiny_skia::Color::from_rgba8(128, 128, 128, 255));
    let mut x = 0;
    for p in parts {
        out.draw_pixmap(
            x as i32,
            0,
            p.as_ref(),
            &tiny_skia::PixmapPaint::default(),
            tiny_skia::Transform::identity(),
            None,
        );
        x += p.width() + 8;
    }
    out
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let (input, out) = (&args[1], &args[2]);
    let mut db = usvg::fontdb::Database::new();
    db.load_system_fonts();
    let db = std::sync::Arc::new(db);
    let mut files: Vec<_> = std::fs::read_dir(input)
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    files.sort();
    let t = Instant::now();
    pele::render("flowchart LR\n A-->B").unwrap();
    println!(
        "pele engine start (load bundle + first render): {:?}",
        t.elapsed()
    );
    for path in files {
        let src = std::fs::read_to_string(&path).unwrap();
        let name = path.file_stem().unwrap().to_string_lossy().to_string();
        let t = Instant::now();
        let m = mermaid::svg(&src);
        let tm = t.elapsed();
        let t = Instant::now();
        let p = pele::render(&src);
        let tp = t.elapsed();
        let t = Instant::now();
        let _ = pele::render(&src);
        let tp2 = t.elapsed();
        println!(
            "{name:10} merman {:>8.2?} {}  pele {:>8.2?} (again {:>8.2?}) {}",
            tm,
            if m.is_ok() { "ok" } else { "ERR" },
            tp,
            tp2,
            match &p {
                Ok(_) => "ok".to_string(),
                Err(e) => format!("ERR {e}"),
            }
        );
        let mut parts = Vec::new();
        if let Ok(svg) = &m {
            parts.push(pixmap(svg, &db, 0xffffff));
        }
        if let Ok(svg) = &p {
            std::fs::write(format!("{out}/{name}.pele.svg"), svg).unwrap();
            parts.push(pixmap(&pele::resolve_vars(svg, LIGHT), &db, 0xffffff));
            parts.push(pixmap(&pele::resolve_vars(svg, DARK), &db, 0x1a1f28));
        }
        if !parts.is_empty() {
            side_by_side(&parts)
                .save_png(format!("{out}/{name}.png"))
                .unwrap();
        }
    }
}
