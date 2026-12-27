//! Writes the icons as the files that packages want, made by the same code as those in the program.
//!
//! ```text
//! cargo run --release -p bolttext-icons -- <folder> [Info.plist]
//!   <folder>/hicolor/48x48/apps/bolttext.png ...    for Linux, in the folders its desktops look into
//!   <folder>/bolttext.icns                          for macOS
//!   <folder>/files/md.icns ...                      for macOS: the icons of files that Info.plist names
//!   <folder>/bolttext.ico                           for the installer of Windows
//! ```

use std::{fs, path::PathBuf};

use tiny_skia::{Pixmap, PixmapPaint, Transform};

#[path = "../../../crates/app/src/ico.rs"]
mod ico;
#[path = "../../../crates/app/src/icon.rs"]
mod icon;

type Failure = Box<dyn std::error::Error>;
/// The kinds of pictures in an `.icns`, and their sides.
type Kinds = [(&'static [u8; 4], u32)];

/// Those of 32 and 64 are for "16 and 32 at twice the points".
const PROGRAM: &Kinds = &[
    (b"ic11", 32),
    (b"ic12", 64),
    (b"ic07", 128),
    (b"ic13", 256),
    (b"ic08", 256),
    (b"ic14", 512),
    (b"ic09", 512),
    (b"ic10", 1024),
];

/// Files are seen in lists too, where they are small, and never larger than this.
const FILES: &Kinds =
    &[(b"icp4", 16), (b"icp5", 32), (b"ic11", 32), (b"ic12", 64), (b"ic07", 128), (b"ic13", 256), (b"ic08", 256)];

fn main() -> Result<(), Failure> {
    let mut given = std::env::args_os().skip(1).map(PathBuf::from);
    let folder = given.next().ok_or("Where to? bolttext-icons <folder> [Info.plist]")?;
    for side in [16, 22, 24, 32, 48, 64, 128, 256, 512] {
        let place = folder.join(format!("hicolor/{side}x{side}/apps"));
        fs::create_dir_all(&place)?;
        fs::write(place.join("bolttext.png"), icon::render(side).encode_png()?)?;
    }
    fs::write(folder.join("bolttext.icns"), icns(PROGRAM, |side| Ok(for_mac(side).encode_png()?))?)?;
    fs::write(folder.join("bolttext.ico"), ico::file(ico::SIZES))?;
    if let Some(list) = given.next() {
        fs::create_dir_all(folder.join("files"))?;
        for name in icons_named_in(&fs::read_to_string(list)?) {
            fs::write(folder.join(format!("files/{name}.icns")), of_file(&name)?)?;
        }
    }
    Ok(())
}

fn icns(kinds: &Kinds, picture: impl Fn(u32) -> Result<Vec<u8>, Failure>) -> Result<Vec<u8>, Failure> {
    let mut inside = Vec::new();
    for (kind, side) in kinds {
        let picture = picture(*side)?;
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
    out.draw_pixmap(edge, edge, icon::render(sheet).as_ref(), &PixmapPaint::default(), Transform::identity(), None);
    out
}

/// What stands behind every `CFBundleTypeIconFile`.
fn icons_named_in(list: &str) -> Vec<String> {
    let names = list.split("<key>CFBundleTypeIconFile</key>").skip(1);
    let names = names.filter_map(|rest| Some(rest.split_once("<string>")?.1.split_once("</string>")?.0.to_string()));
    names.collect()
}

/// The icon of a kind of file as macOS wants it, out of that for Windows.
fn of_file(name: &str) -> Result<Vec<u8>, Failure> {
    let file = concat!(env!("CARGO_MANIFEST_DIR"), "/../../crates/app/icon/files/");
    let file = fs::read(format!("{file}{name}.ico")).map_err(|error| format!("{name}.ico: {error}"))?;
    let number = |at: usize| u32::from_le_bytes(file[at..at + 4].try_into().expect("four bytes")) as usize;
    let count = u16::from_le_bytes([file[4], file[5]]) as usize;
    let own = |side: u32| {
        let entry = (0..count).map(|n| 6 + n * 16).find(|at| file[*at] as u32 == side % 256)?;
        let (long, from) = (number(entry + 8), number(entry + 12));
        Some(file[from..from + long].to_vec())
    };
    icns(FILES, |side| match own(side) {
        Some(picture) => Ok(picture),
        None => {
            let largest = Pixmap::decode_png(&own(256).ok_or("an icon without its largest picture")?)?;
            Ok(icon::smaller(&largest, side).encode_png()?)
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every part says what it is and how long; a picture of that size stands in it.
    fn check(file: &[u8], kinds: &Kinds) -> Vec<Pixmap> {
        let number = |at: usize| u32::from_be_bytes(file[at..at + 4].try_into().unwrap()) as usize;
        assert_eq!((&file[..4], number(4)), (&b"icns"[..], file.len()));
        let mut at = 8;
        let pictures = kinds.iter().map(|(kind, side)| {
            assert_eq!(&file[at..at + 4], *kind);
            let picture = Pixmap::decode_png(&file[at + 8..at + number(at + 4)]).unwrap();
            assert_eq!((picture.width(), picture.height()), (*side, *side));
            at += number(at + 4);
            picture
        });
        let pictures = pictures.collect();
        assert_eq!(at, file.len());
        pictures
    }

    #[test]
    fn the_file_for_macos_says_how_long_its_parts_are() {
        let file = icns(PROGRAM, |side| Ok(for_mac(side).encode_png()?)).unwrap();
        for picture in check(&file, PROGRAM) {
            assert_eq!(picture.pixel(0, picture.width() / 2).unwrap().alpha(), 0, "a free border");
        }
    }

    #[test]
    fn every_kind_of_file_macos_is_told_about_has_its_icon() {
        let names = icons_named_in(include_str!("../../../packaging/macos/Info.plist"));
        assert!(names.len() > 20 && names.contains(&"md".to_string()));
        for name in names {
            check(&of_file(&name).unwrap(), FILES);
        }
    }
}
