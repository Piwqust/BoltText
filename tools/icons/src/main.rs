//! Writes the icon as the files that packages want, made by the same code as the one in the program.
//!
//! ```text
//! cargo run --release -p bolttext-icons -- <folder>
//!   <folder>/hicolor/48x48/apps/bolttext.png ...    for Linux, in the folders its desktops look into
//!   <folder>/bolttext.icns                          for macOS
//!   <folder>/bolttext.ico                           for the installer of Windows
//! ```

use std::{fs, path::PathBuf};

use tiny_skia::{Pixmap, PixmapPaint, Transform};

#[path = "../../../crates/app/src/ico.rs"]
mod ico;
#[path = "../../../crates/app/src/icon.rs"]
mod icon;

/// The kinds of pictures in an `.icns`, and their sides. Those of 32 and 64 are for "16 and 32 at twice the points".
const KINDS: &[(&[u8; 4], u32)] = &[
    (b"ic11", 32),
    (b"ic12", 64),
    (b"ic07", 128),
    (b"ic13", 256),
    (b"ic08", 256),
    (b"ic14", 512),
    (b"ic09", 512),
    (b"ic10", 1024),
];

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let folder = std::env::args_os().nth(1).map(PathBuf::from).ok_or("Where to? bolttext-icons <folder>")?;
    for side in [16, 22, 24, 32, 48, 64, 128, 256, 512] {
        let place = folder.join(format!("hicolor/{side}x{side}/apps"));
        fs::create_dir_all(&place)?;
        fs::write(place.join("bolttext.png"), icon::render(side, false).encode_png()?)?;
    }
    fs::write(folder.join("bolttext.icns"), icns()?)?;
    fs::write(folder.join("bolttext.ico"), ico::file(ico::SIZES))?;
    Ok(())
}

fn icns() -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    let mut inside = Vec::new();
    for (kind, side) in KINDS {
        let picture = for_mac(*side).encode_png()?;
        inside.extend_from_slice(*kind);
        inside.extend_from_slice(&(picture.len() as u32 + 8).to_be_bytes());
        inside.extend_from_slice(&picture);
    }
    let mut out = b"icns".to_vec();
    out.extend_from_slice(&(inside.len() as u32 + 8).to_be_bytes());
    out.extend_from_slice(&inside);
    Ok(out)
}

/// The icons of macOS leave a free border around the tile, a tenth of the side.
fn for_mac(side: u32) -> Pixmap {
    let sheet = (side as f32 * 0.805).round() as u32;
    let edge = ((side - sheet) / 2) as i32;
    let mut out = Pixmap::new(side, side).expect("an icon has a size");
    out.draw_pixmap(
        edge,
        edge,
        icon::render(sheet, false).as_ref(),
        &PixmapPaint::default(),
        Transform::identity(),
        None,
    );
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_file_for_macos_says_how_long_its_parts_are() {
        let file = icns().unwrap();
        let number = |at: usize| u32::from_be_bytes(file[at..at + 4].try_into().unwrap()) as usize;
        assert_eq!((&file[..4], number(4)), (&b"icns"[..], file.len()));
        let mut at = 8;
        for (kind, side) in KINDS {
            assert_eq!(&file[at..at + 4], *kind);
            let picture = Pixmap::decode_png(&file[at + 8..at + number(at + 4)]).unwrap();
            assert_eq!((picture.width(), picture.height()), (*side, *side));
            assert_eq!(picture.pixel(0, side / 2).unwrap().alpha(), 0, "a free border");
            at += number(at + 4);
        }
        assert_eq!(at, file.len());
    }
}
