//! The icon of a file: a page with its ending marked on it, the same as in the folders of Windows and macOS. They come from
//! `tools/brand`, drawn for every size of dots, and are painted dot on dot: made larger or smaller their letters could not be
//! read.

use std::{
    cell::RefCell,
    collections::{HashMap, hash_map::Entry},
    path::Path,
    sync::{Arc, OnceLock},
};

use bolttext_core::kinds::FileKind;
use gpui_kit::{
    AnyElement, App, Bounds, Corners, IntoElement as _, Pixels, RenderImage, Styled as _, Window, canvas, point, px,
    size,
};

use crate::theme::u;

/// The endings, in the order in which the icons stand on the sheets.
const LIST: &str = include_str!("../icon/files.txt");

/// So many icons stand beside each other on a sheet.
const ACROSS: usize = 16;

/// How many dots an icon has, and the sheet with all of them.
const SHEETS: [(u32, &[u8]); 6] = [
    (16, include_bytes!("../icon/files/16.png")),
    (20, include_bytes!("../icon/files/20.png")),
    (24, include_bytes!("../icon/files/24.png")),
    (32, include_bytes!("../icon/files/32.png")),
    (40, include_bytes!("../icon/files/40.png")),
    (48, include_bytes!("../icon/files/48.png")),
];

/// The place on the sheets of every ending, and of the icons for those nobody knows by their names.
fn places() -> &'static HashMap<&'static str, usize> {
    static PLACES: OnceLock<HashMap<&str, usize>> = OnceLock::new();
    PLACES.get_or_init(|| {
        let lines = LIST.lines().filter(|line| !line.is_empty() && !line.starts_with('#'));
        let each = |(at, line): (usize, &'static str)| line.split(' ').skip(1).map(move |word| (word, at));
        lines.enumerate().flat_map(each).collect()
    })
}

/// The icon of the file with this name. Nothing is asked of the disk.
pub fn of_file(path: &Path, side: f32) -> AnyElement {
    let name = path.file_name().map(|name| name.to_string_lossy().to_lowercase()).unwrap_or_default();
    painted(place_of(&name, FileKind::of(path)), side)
}

/// The same for a text that has no file yet.
pub fn of_kind(kind: FileKind, side: f32) -> AnyElement {
    painted(place_of("", kind), side)
}

fn place_of(name: &str, kind: FileKind) -> usize {
    let ending = match name.rsplit_once('.') {
        // ".env.local" and ".env" are the same to those who write them.
        _ if name == ".env" || name.starts_with(".env.") => "env",
        Some((_, ending)) => ending,
        None => match name {
            "makefile" => "make",
            "dockerfile" => "dockerfile",
            "" | "license" | "licence" | "copying" | "notice" | "authors" | "readme" | "changelog" | "todo" => "txt",
            _ => "",
        },
    };
    let known = places().get(ending).filter(|_| !ending.is_empty() && !(name.is_empty() && kind != FileKind::Text));
    let nameless = match kind {
        FileKind::Markdown => "md",
        FileKind::Text => "any-text",
        FileKind::Data => "any-data",
        FileKind::Code => "any-code",
        FileKind::Image | FileKind::Other => "blank",
    };
    *known.unwrap_or_else(|| &places()[nameless])
}

fn painted(at: usize, side: f32) -> AnyElement {
    let paint = move |place: Bounds<Pixels>, (), window: &mut Window, _: &mut App| {
        let side = nearest(SHEETS.iter().map(|(side, _)| *side), place, window);
        if let Some(image) = cut(side, at) {
            paint(image, side, place, window);
        }
    };
    canvas(|_, _, _| (), paint).size(u(side)).flex_none().into_any_element()
}

/// The icon of the program.
pub fn of_program(side: f32) -> AnyElement {
    const READY: [(u32, &[u8]); 6] = [
        (64, include_bytes!("../icon/sign/64.png")),
        (72, include_bytes!("../icon/sign/72.png")),
        (80, include_bytes!("../icon/sign/80.png")),
        (96, include_bytes!("../icon/sign/96.png")),
        (128, include_bytes!("../icon/sign/128.png")),
        (256, include_bytes!("../icon/sign/256.png")),
    ];
    thread_local! {
        static SEEN: RefCell<HashMap<u32, Arc<RenderImage>>> = RefCell::default();
    }
    let paint = |place: Bounds<Pixels>, (), window: &mut Window, _: &mut App| {
        let side = nearest(READY.iter().map(|(side, _)| *side), place, window);
        let image = SEEN.with_borrow_mut(|seen| {
            if let Entry::Vacant(free) = seen.entry(side) {
                let (_, file) = READY.iter().find(|(ready, _)| *ready == side)?;
                free.insert(Arc::new(RenderImage::new(vec![image::Frame::new(open(file)?)])));
            }
            seen.get(&side).cloned()
        });
        if let Some(image) = image {
            paint(image, side, place, window);
        }
    };
    canvas(|_, _, _| (), paint).size(u(side)).flex_none().into_any_element()
}

/// The size that comes nearest to what a place has in dots.
fn nearest(sides: impl Iterator<Item = u32>, place: Bounds<Pixels>, window: &Window) -> u32 {
    let wanted = f32::from(place.size.width) * window.scale_factor();
    let far = |side: &u32| (*side as f32 - wanted).abs();
    sides.min_by(|a, b| far(a).total_cmp(&far(b))).unwrap_or(16)
}

/// Dot on dot, in the middle of the place: a picture is taken as it is and made neither larger nor smaller.
fn paint(image: Arc<RenderImage>, side: u32, place: Bounds<Pixels>, window: &mut Window) {
    let dots = window.scale_factor();
    let whole = |middle: Pixels| ((f32::from(middle) * dots - side as f32 / 2.0).round()) / dots;
    let (middle, wide) = (place.center(), px(side as f32 / dots));
    let place = Bounds::new(point(px(whole(middle.x)), px(whole(middle.y))), size(wide, wide));
    let _ = window.paint_image(place, place, Corners::default(), image, 0, false);
}

fn cut(side: u32, at: usize) -> Option<Arc<RenderImage>> {
    thread_local! {
        static SEEN: RefCell<HashMap<(u32, usize), Arc<RenderImage>>> = RefCell::default();
        static OPEN: RefCell<HashMap<u32, image::RgbaImage>> = RefCell::default();
    }
    if let Some(image) = SEEN.with_borrow(|seen| seen.get(&(side, at)).cloned()) {
        return Some(image);
    }
    let picture = OPEN.with_borrow_mut(|open| {
        if let Entry::Vacant(free) = open.entry(side) {
            free.insert(sheet(side)?);
        }
        let (x, y) = ((at % ACROSS) as u32 * side, (at / ACROSS) as u32 * side);
        Some(image::imageops::crop_imm(open.get(&side)?, x, y, side, side).to_image())
    })?;
    let image = Arc::new(RenderImage::new(vec![image::Frame::new(picture)]));
    SEEN.with_borrow_mut(|seen| seen.insert((side, at), image.clone()));
    Some(image)
}

fn sheet(side: u32) -> Option<image::RgbaImage> {
    open(SHEETS.iter().find(|(known, _)| *known == side)?.1)
}

/// Blue first, as GPUI wants it.
fn open(file: &[u8]) -> Option<image::RgbaImage> {
    let map = resvg::tiny_skia::Pixmap::decode_png(file).ok()?;
    let dots = map.pixels().iter().flat_map(|dot| {
        let dot = dot.demultiply();
        [dot.blue(), dot.green(), dot.red(), dot.alpha()]
    });
    image::RgbaImage::from_raw(map.width(), map.height(), dots.collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Number, name, endings.
    fn rows() -> Vec<(Option<u16>, &'static str, Vec<&'static str>)> {
        let lines = LIST.lines().filter(|line| !line.is_empty() && !line.starts_with('#'));
        let row = |line: &'static str| {
            let mut words = line.split(' ');
            (words.next().unwrap().parse().ok(), words.next().unwrap(), words.collect())
        };
        lines.map(row).collect()
    }

    #[test]
    fn every_sheet_holds_every_icon() {
        for (side, _) in SHEETS {
            let sheet = sheet(side).unwrap();
            assert_eq!(sheet.width(), side * ACROSS as u32);
            assert_eq!(sheet.height(), side * rows().len().div_ceil(ACROSS) as u32);
            for at in 0..rows().len() {
                let (x, y) = ((at % ACROSS) as u32 * side, (at / ACROSS) as u32 * side);
                let icon = image::imageops::crop_imm(&sheet, x, y, side, side).to_image();
                assert!(icon.pixels().filter(|dot| dot[3] == 255).count() as u32 > side * side / 2, "{side}: {at}");
            }
        }
    }

    #[test]
    fn a_name_finds_its_icon() {
        let rows = rows();
        let icon = |name: &str| rows[place_of(&name.to_lowercase(), FileKind::of(Path::new(name)))].1;
        for (name, wanted) in [
            ("Заметки.md", "md"),
            ("notes.MARKDOWN", "md"),
            ("letter.txt", "txt"),
            ("README", "txt"),
            ("archive.tar.gz", "gz"),
            (".gitignore", "gitignore"),
            (".env.local", "env"),
            ("Makefile", "make"),
            ("Dockerfile", "dockerfile"),
            ("a.yaml", "yaml"),
            ("a.yml", "yml"),
            ("film.aep", "aep"),
            ("nobody.knows-this", "any-code"),
            ("no-ending", "any-text"),
            ("photo.jpeg", "jpg"),
            ("font.woff2", "woff"),
        ] {
            assert_eq!(icon(name), wanted, "{name}");
        }
        for (kind, wanted) in [(FileKind::Markdown, "md"), (FileKind::Text, "txt"), (FileKind::Data, "any-data")] {
            assert_eq!(rows[place_of("", kind)].1, wanted);
        }
    }

    /// Windows shows the icon with the number that the installer writes down. Both lists have to speak of the same.
    #[test]
    fn windows_is_told_the_right_numbers() {
        let known: HashMap<&str, Option<u16>> =
            rows().into_iter().flat_map(|(number, _, endings)| endings.into_iter().map(move |e| (e, number))).collect();
        let types = include_str!("../../../packaging/windows/types.txt");
        let mut count = 0;
        for word in types.lines().filter(|l| !l.is_empty() && !l.starts_with('#')).flat_map(|line| {
            let (_, words) = line.rsplit_once('|').unwrap();
            words.split(' ')
        }) {
            let (ending, number) = word.split_once(':').expect("an ending and its number");
            let ending = ending.strip_prefix('.').unwrap();
            assert_eq!(known.get(ending).copied().flatten(), number.parse().ok(), "{ending}");
            count += 1;
        }
        assert!(count > 100);
        let mut numbers: Vec<u16> = rows().iter().filter_map(|row| row.0).collect();
        let all = numbers.len();
        numbers.sort_unstable();
        numbers.dedup();
        assert_eq!(numbers.len(), all, "a number stands for one icon");
        assert!(numbers[0] > 1, "the first one is that of the program");
    }
}
