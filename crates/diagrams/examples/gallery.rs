//! Draws every source in `examples/gallery` on a light and on a dark page and writes PNGs, to be looked at:
//! `cargo run -p letterpin-diagrams --example gallery -- <folder> [part of a name] [another folder of sources]`.

use std::{fs, path::Path, sync::Arc, time::Instant};

use letterpin_diagrams::{Kind, Style, draw};
use resvg::{tiny_skia, usvg};

fn main() {
    let mut words = std::env::args().skip(1);
    let out = words.next().expect("the folder to write to");
    let only = words.next().unwrap_or_default();
    fs::create_dir_all(&out).unwrap();
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let from = words.next().map_or(here.join("examples/gallery"), Into::into);
    let mut options = usvg::Options::default();
    let fonts = Arc::make_mut(&mut options.fontdb);
    fonts.load_system_fonts();
    fonts.load_fonts_dir(here.join("../app/assets/fonts"));

    let mut sources: Vec<_> = fs::read_dir(from).unwrap().map(|f| f.unwrap().path()).collect();
    sources.sort();
    for path in sources {
        let name = path.file_stem().unwrap().to_string_lossy().into_owned();
        let kind = match path.extension().and_then(|end| end.to_str()) {
            Some("mmd") => Kind::Mermaid,
            Some("flow") => Kind::Flowchart,
            Some("seq") => Kind::Sequence,
            Some("puml") => Kind::PlantUml,
            _ => Kind::VegaLite,
        };
        if !path.file_name().unwrap().to_string_lossy().contains(&only) {
            continue;
        }
        let source = fs::read_to_string(&path).unwrap();
        for (tone, style) in [("light", light()), ("dark", dark())] {
            let start = Instant::now();
            let drawing = match draw(kind, &source, &style) {
                Ok(drawing) => drawing,
                Err(mistake) => {
                    println!("{name}: {mistake:?}");
                    break;
                }
            };
            let took = start.elapsed();
            fs::write(format!("{out}/{name}-{tone}.svg"), &drawing.svg).unwrap();
            let tree = match usvg::Tree::from_str(&drawing.svg, &options) {
                Ok(tree) => tree,
                Err(error) => {
                    println!("{name}: usvg: {error}");
                    break;
                }
            };
            println!("{name}-{tone}: {}x{} in {took:?}", drawing.width, drawing.height);
            let scale = 1.5;
            let size = |side: f32| (side * scale).ceil() as u32;
            let mut picture = tiny_skia::Pixmap::new(size(drawing.width), size(drawing.height)).unwrap();
            let [r, g, b] = style.paper;
            picture.fill(tiny_skia::Color::from_rgba8(r, g, b, 255));
            resvg::render(&tree, tiny_skia::Transform::from_scale(scale, scale), &mut picture.as_mut());
            picture.save_png(format!("{out}/{name}-{tone}.png")).unwrap();
        }
    }
}

fn light() -> Style {
    Style {
        dark: false,
        paper: [0xFD, 0xFC, 0xFA],
        panel: [0xF6, 0xF3, 0xEE],
        ink: [0x2A, 0x28, 0x25],
        soft: [0x6E, 0x69, 0x62],
        line: [0xE6, 0xE1, 0xD9],
        accent: [0xBC, 0x52, 0x29],
        font: "Inter".into(),
        font_size: 14.0,
    }
}

fn dark() -> Style {
    Style {
        dark: true,
        paper: [0x12, 0x16, 0x1F],
        panel: [0x18, 0x1D, 0x29],
        ink: [0xD2, 0xD9, 0xE5],
        soft: [0x87, 0x93, 0xA7],
        line: [0x21, 0x28, 0x38],
        accent: [0x6E, 0xA8, 0xFF],
        font: "Inter".into(),
        font_size: 14.0,
    }
}
