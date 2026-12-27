//! The icon as an `.ico` of Windows: several sizes in one file, small ones as pictures of 32 bits and large ones as PNG.

use super::icon;

/// Those Windows asks for on screens of 100 to 300 %: beside a name, in the taskbar, on the desktop.
pub const SIZES: &[u32] = &[16, 20, 24, 30, 32, 36, 40, 48, 60, 64, 72, 80, 96, 128, 256];

pub fn file(sizes: &[u32]) -> Vec<u8> {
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
    let pixels = icon::render(side);
    if side > 64 {
        return pixels.encode_png().expect("a picture can be written");
    }
    let pixels = pixels.pixels();
    let mut out = Vec::new();
    out.extend_from_slice(&40u32.to_le_bytes());
    out.extend_from_slice(&(side as i32).to_le_bytes());
    // The height counts the colours and the mask.
    out.extend_from_slice(&((side * 2) as i32).to_le_bytes());
    out.extend_from_slice(&[1, 0, 32, 0]);
    out.extend_from_slice(&[0u8; 24]);
    for y in (0..side as usize).rev() {
        for x in 0..side as usize {
            let c = pixels[y * side as usize + x].demultiply();
            out.extend_from_slice(&[c.blue(), c.green(), c.red(), c.alpha()]);
        }
    }
    // The mask is empty: the transparency does its work.
    out.resize(out.len() + (side.div_ceil(32) * 4 * side) as usize, 0);
    out
}
