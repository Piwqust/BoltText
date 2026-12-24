use std::{env, fs, path::PathBuf};

#[path = "src/icon.rs"]
mod icon;

fn main() {
    println!("cargo:rerun-if-changed=src/icon.rs");
    println!("cargo:rerun-if-changed=build.rs");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let ico = PathBuf::from(env::var("OUT_DIR").unwrap()).join("folio.ico");
    fs::write(&ico, icon_file(&[16, 20, 24, 32, 40, 48, 64, 128, 256])).unwrap();
    let mut resource = winresource::WindowsResource::new();
    resource.set_icon(ico.to_str().unwrap());
    resource.set("ProductName", "Folio");
    resource.set("FileDescription", "Folio");
    resource.compile().unwrap();
}

/// Packs the icon at several sizes into one .ico of 32-bit pictures.
fn icon_file(sizes: &[u32]) -> Vec<u8> {
    let pictures: Vec<Vec<u8>> = sizes.iter().map(|s| picture(*s)).collect();
    let mut out = Vec::new();
    out.extend_from_slice(&[0, 0, 1, 0]);
    out.extend_from_slice(&(sizes.len() as u16).to_le_bytes());
    let mut place = 6 + 16 * sizes.len() as u32;
    for (size, picture) in sizes.iter().zip(&pictures) {
        let side = if *size >= 256 { 0 } else { *size as u8 };
        out.extend_from_slice(&[side, side, 0, 0, 1, 0, 32, 0]);
        out.extend_from_slice(&(picture.len() as u32).to_le_bytes());
        out.extend_from_slice(&place.to_le_bytes());
        place += picture.len() as u32;
    }
    pictures.iter().for_each(|p| out.extend_from_slice(p));
    out
}

fn picture(side: u32) -> Vec<u8> {
    let rgba = icon::render(side);
    let mut out = Vec::new();
    out.extend_from_slice(&40u32.to_le_bytes());
    out.extend_from_slice(&(side as i32).to_le_bytes());
    // The height counts the colours and the mask.
    out.extend_from_slice(&((side * 2) as i32).to_le_bytes());
    out.extend_from_slice(&[1, 0, 32, 0]);
    out.extend_from_slice(&[0u8; 24]);
    for y in (0..side as usize).rev() {
        for x in 0..side as usize {
            let i = (y * side as usize + x) * 4;
            out.extend_from_slice(&[rgba[i + 2], rgba[i + 1], rgba[i], rgba[i + 3]]);
        }
    }
    // The mask is empty: the transparency does its work.
    out.resize(out.len() + (side.div_ceil(32) * 4 * side) as usize, 0);
    out
}
