//! Pictures that come into a text: pasted, dropped, chosen. Where they are kept is for the person to say.

use std::{
    hash::{DefaultHasher, Hash as _, Hasher as _},
    ops::Range,
    path::{Path, PathBuf},
    process::Command,
};

use gpui_kit::{AppContext as _, Context, ImageFormat};
use bolttext_core::{
    Selection,
    buffer::{Doing, Lines as _},
    kinds::FileKind,
};

use super::{Editor, EditorEvent};
use crate::{
    i18n::t,
    settings::{PictureTo, Settings},
};

pub(super) fn is_picture(path: &Path) -> bool {
    FileKind::of(path) == FileKind::Image
}

/// A picture on its way into the text.
pub(super) enum Source {
    File(PathBuf),
    Data(ImageFormat, Vec<u8>),
}

/// A picture as the text speaks of it, in Markdown or as a tag.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub(super) struct Shown {
    pub address: String,
    pub alt: String,
    pub title: String,
    /// As it is written: in points, or a share such as `50%`.
    pub width: Option<String>,
    /// "left", "center" or "right".
    pub align: Option<String>,
    /// Whatever else the tag says.
    pub others: Vec<(String, String)>,
}

/// What a tag says, name by name.
fn attributes(tag: &str) -> Vec<(String, String)> {
    let mut rest = tag.trim_start_matches("<img").trim_end_matches('>').trim_end_matches('/').trim();
    let mut out = Vec::new();
    while !rest.is_empty() {
        let end = rest.find(|c: char| c.is_whitespace() || c == '=').unwrap_or(rest.len());
        let name = rest[..end].to_ascii_lowercase();
        rest = rest[end..].trim_start();
        let mut value = "";
        if let Some(after) = rest.strip_prefix('=') {
            rest = after.trim_start();
            let quote = rest.chars().next().filter(|c| matches!(c, '"' | '\''));
            let from = quote.is_some() as usize;
            let close = |c: char| quote.map_or(c.is_whitespace(), |q| c == q);
            let to = rest[from..].find(close).map_or(rest.len(), |at| from + at);
            value = &rest[from..to];
            rest = rest[(to + from).min(rest.len())..].trim_start();
        }
        let plain = value.replace("&quot;", "\"").replace("&lt;", "<").replace("&gt;", ">").replace("&amp;", "&");
        if !name.is_empty() {
            out.push((name, plain));
        }
    }
    out
}

/// Whether every bracket of a text has its other half, not counting those behind a backslash.
fn is_paired(text: &str, open: char, close: char) -> bool {
    let (mut depth, mut escaped) = (0, false);
    for letter in text.chars() {
        depth += (!escaped && letter == open) as i32 - (!escaped && letter == close) as i32;
        if depth < 0 {
            return false;
        }
        escaped = letter == '\\' && !escaped;
    }
    depth == 0 && !escaped
}

/// Words as they can stand between the square brackets of a link or a picture: one without its other half would end them.
pub(super) fn bracketed(text: &str) -> String {
    if is_paired(text, '[', ']') {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len() + 2);
    let mut escaped = false;
    for letter in text.chars() {
        if !escaped && matches!(letter, '[' | ']') {
            out.push('\\');
        }
        out.push(letter);
        escaped = letter == '\\' && !escaped;
    }
    // One backslash at the very end would take the bracket behind it for a letter.
    if escaped {
        out.push('\\');
    }
    out
}

/// An address that was copied as it can stand between round brackets. It stays as it is as long as that works.
pub(super) fn parenthesed(address: &str) -> String {
    if is_paired(address, '(', ')') { address.to_string() } else { encoded(address) }
}

/// Where the square bracket is that ends what begins the text.
fn closing(text: &str) -> Option<usize> {
    let (mut depth, mut escaped) = (0, false);
    for (at, letter) in text.char_indices() {
        match letter {
            '[' if !escaped => depth += 1,
            ']' if !escaped && depth == 0 => return Some(at),
            ']' if !escaped => depth -= 1,
            _ => {}
        }
        escaped = letter == '\\' && !escaped;
    }
    None
}

/// The words of a title without the signs it is written with.
fn untitled(text: &str) -> String {
    let signs = [('"', '"'), ('\'', '\''), ('(', ')')];
    let inside = signs.iter().find_map(|(open, close)| text.strip_prefix(*open)?.strip_suffix(*close));
    inside.unwrap_or(text).replace("\\\"", "\"")
}

impl Shown {
    /// Reads `![alt](address "title")` or `<img src="…">`.
    pub fn read(text: &str) -> Option<Self> {
        let text = text.trim();
        if text.starts_with("<img") {
            let mut others = attributes(text);
            let mut take = |name: &str| others.iter().position(|o| o.0 == name).map(|at| others.remove(at).1);
            return Some(Self {
                address: take("src")?,
                alt: take("alt").unwrap_or_default(),
                title: take("title").unwrap_or_default(),
                width: take("width"),
                align: take("data-align").or_else(|| take("align")),
                others,
            });
        }
        let inside = text.strip_prefix("![")?;
        let (alt, rest) = inside.split_at(closing(inside)?);
        let rest = rest.strip_prefix("](")?.strip_suffix(')')?.trim();
        let (address, title) = match rest.strip_prefix('<').and_then(|rest| rest.split_once('>')) {
            Some(parts) => parts,
            None => rest.split_at(rest.find([' ', '\t']).unwrap_or(rest.len())),
        };
        Some(Self { address: address.into(), alt: alt.into(), title: untitled(title.trim()), ..Self::default() })
    }

    /// The height goes with the width, or the picture would be out of shape.
    pub fn set_width(&mut self, width: Option<String>) {
        self.width = width;
        self.others.retain(|(name, _)| name != "height");
    }

    /// In Markdown as long as that can say it all.
    pub fn write(&self) -> String {
        if self.width.is_none() && self.align.is_none() && self.others.is_empty() {
            let title = self.title.replace('"', "\\\"");
            let title = if title.is_empty() { title } else { format!(" \"{title}\"") };
            return format!("![{}]({}{title})", bracketed(&self.alt), encoded(&self.address));
        }
        let value =
            |text: &str| text.replace('&', "&amp;").replace('"', "&quot;").replace('<', "&lt;").replace('>', "&gt;");
        let mut out = format!("<img src=\"{}\"", value(&self.address));
        let mut put = |name: &str, text: &str| out.push_str(&format!(" {name}=\"{}\"", value(text)));
        if !self.alt.is_empty() {
            put("alt", &self.alt);
        }
        if !self.title.is_empty() {
            put("title", &self.title);
        }
        if let Some(width) = &self.width {
            put("width", width);
        }
        if let Some(align) = &self.align {
            put("data-align", align);
        }
        for (name, text) in &self.others {
            put(name, text);
        }
        out + ">"
    }
}

/// An address that can stand between round brackets.
fn encoded(address: &str) -> String {
    address.replace(' ', "%20").replace('(', "%28").replace(')', "%29")
}

/// A path as it is written in a text: from the folder of the text on, if it lies there.
pub(super) fn written(path: &Path, beside: Option<&Path>) -> String {
    let short = beside.and_then(|folder| path.strip_prefix(folder).ok()).unwrap_or(path);
    let short = short.to_string_lossy();
    // Elsewhere a backslash is a letter of the name like any other.
    let short = if cfg!(windows) { short.replace('\\', "/") } else { short.into_owned() };
    encoded(&short.replace('%', "%25").replace('#', "%23"))
}

/// Where pictures go, and whether that is in order.
struct Keep {
    to: PictureTo,
    folder: PathBuf,
    beside: Option<PathBuf>,
    script: String,
}

impl Keep {
    /// Puts a file into the folder. One with the same content is there once.
    fn store(&self, name: &str, extension: &str, bytes: &[u8]) -> std::io::Result<PathBuf> {
        std::fs::create_dir_all(&self.folder)?;
        let mut hash = DefaultHasher::new();
        bytes.hash(&mut hash);
        let hash = format!("{:08x}", hash.finish() as u32);
        let names = if name.is_empty() {
            vec![format!("image-{hash}.{extension}")]
        } else {
            vec![format!("{name}.{extension}"), format!("{name}-{hash}.{extension}")]
        };
        for name in &names {
            let path = self.folder.join(name);
            match std::fs::read(&path) {
                Ok(there) if there == bytes => return Ok(path),
                Ok(_) => continue,
                Err(_) => {
                    std::fs::write(&path, bytes)?;
                    return Ok(path);
                }
            }
        }
        Err(std::io::ErrorKind::AlreadyExists.into())
    }

    fn copy(&self, source: &Source) -> std::io::Result<PathBuf> {
        match source {
            Source::File(path) => {
                let part = |part: Option<&std::ffi::OsStr>| part.map(|p| p.to_string_lossy().into_owned());
                let name = part(path.file_stem()).unwrap_or_default();
                self.store(&name, &part(path.extension()).unwrap_or_default(), &std::fs::read(path)?)
            }
            Source::Data(format, bytes) => self.store("", extension(*format), bytes),
        }
    }

    /// The address of a picture, and what went wrong on the way.
    fn address(&self, source: Source) -> Result<(String, Option<String>), String> {
        let failed = |error: std::io::Error| {
            format!("{}: {error}", t("Couldn’t save the image", "Не удалось сохранить картинку"))
        };
        let beside = self.beside.as_deref();
        if self.to == PictureTo::Stay
            && let Source::File(path) = &source
        {
            return Ok((written(path, beside), None));
        }
        let run = self.to == PictureTo::Script && !self.script.is_empty();
        if run && let Source::File(path) = &source {
            return Ok(match upload(&self.script, path) {
                Ok(address) => (address, None),
                Err(error) => (written(&self.copy(&source).map_err(failed)?, beside), Some(error)),
            });
        }
        let kept = self.copy(&source).map_err(failed)?;
        if run {
            return Ok(match upload(&self.script, &kept) {
                Ok(address) => (address, None),
                Err(error) => (written(&kept, beside), Some(error)),
            });
        }
        Ok((written(&kept, beside), None))
    }
}

fn extension(format: ImageFormat) -> &'static str {
    match format {
        ImageFormat::Jpeg => "jpg",
        ImageFormat::Webp => "webp",
        ImageFormat::Gif => "gif",
        ImageFormat::Svg => "svg",
        ImageFormat::Bmp => "bmp",
        ImageFormat::Tiff => "tiff",
        _ => "png",
    }
}

/// Gives a picture to the program the person has chosen for this. It prints the address in its last line.
fn upload(script: &str, picture: &Path) -> Result<String, String> {
    let is_powershell = script.to_lowercase().ends_with(".ps1");
    let mut command = if is_powershell {
        let mut command = Command::new(if cfg!(windows) { "powershell" } else { "pwsh" });
        command.args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File", script]);
        command
    } else {
        Command::new(script)
    };
    command.arg(picture);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        const NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(NO_WINDOW);
    }
    let said = t("The image was not sent", "Картинка не отправлена");
    let output = command.output().map_err(|error| format!("{said}: {error}"))?;
    let text = String::from_utf8_lossy(&output.stdout);
    let last = text.lines().map(str::trim).rfind(|l| !l.is_empty()).unwrap_or_default();
    if output.status.success() && !last.is_empty() && !last.contains(char::is_whitespace) {
        Ok(last.to_string())
    } else {
        Err(said.into())
    }
}

impl Editor {
    fn keeping(&self, cx: &Context<Self>) -> Keep {
        let settings = cx.global::<Settings>();
        let beside = self.file.path.as_ref().and_then(|p| p.parent()).map(Path::to_path_buf);
        let name = self.file.path.as_ref().and_then(|p| p.file_stem()).map(|n| n.to_string_lossy().into_owned());
        let wanted = settings.picture_folder.replace("${filename}", &name.unwrap_or_default());
        let wanted = Path::new(if wanted.trim().is_empty() { "assets" } else { wanted.trim() });
        let folder = match &beside {
            _ if wanted.is_absolute() => wanted.to_path_buf(),
            Some(folder) if settings.picture_beside => folder.join(wanted),
            // A text without a file has no place beside it.
            _ => settings.folder().join("images"),
        };
        Keep { to: settings.picture_to, folder, beside, script: settings.picture_script.clone() }
    }

    /// Finds an address for pictures on another thread and gives them to `then`, unless there are none.
    pub(super) fn keep_pictures(
        &mut self,
        sources: Vec<Source>,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Self, Vec<String>, &mut Context<Self>) + 'static,
    ) {
        if sources.is_empty() || !self.may_write(cx) {
            return;
        }
        let keep = self.keeping(cx);
        let work = cx.background_spawn(async move { sources.into_iter().map(|s| keep.address(s)).collect::<Vec<_>>() });
        cx.spawn(async move |this, cx| {
            let done = work.await;
            let _ = this.update(cx, |this, cx| {
                let mut addresses = Vec::new();
                for one in done {
                    let trouble = match one {
                        Ok((address, trouble)) => {
                            addresses.push(address);
                            trouble
                        }
                        Err(trouble) => Some(trouble),
                    };
                    if let Some(trouble) = trouble {
                        cx.emit(EditorEvent::Say(trouble));
                    }
                }
                if !addresses.is_empty() {
                    then(this, addresses, cx);
                }
            });
        })
        .detach();
    }

    /// Pictures at the caret, in place of what is selected.
    pub(super) fn paste_pictures(&mut self, sources: Vec<Source>, cx: &mut Context<Self>) {
        self.keep_pictures(sources, cx, |this, addresses, cx| {
            let text: Vec<String> = addresses.iter().map(|a| format!("![]({a})")).collect();
            this.write(&text.join("\n\n"), Doing::Other, cx);
        });
    }

    /// Pictures as paragraphs of their own before a line.
    pub(super) fn drop_pictures(&mut self, sources: Vec<Source>, before: usize, cx: &mut Context<Self>) {
        self.keep_pictures(sources, cx, move |this, addresses, cx| {
            let text: Vec<String> = addresses.iter().map(|a| format!("![]({a})")).collect();
            this.insert_between(before, &text.join("\n\n"), cx);
        });
    }

    /// Puts whole blocks before a line, with one empty line on both sides.
    pub(super) fn insert_between(&mut self, before: usize, text: &str, cx: &mut Context<Self>) {
        let count = self.rope().line_count();
        let below = (before..count).find(|n| !self.is_empty_line(*n));
        let above = (0..before.min(count)).rfind(|n| !self.is_empty_line(*n));
        let (range, new, inside): (Range<usize>, String, usize) = match (above, below) {
            (Some(above), Some(below)) => {
                let end = self.end_of(above);
                (end..self.start_of(below), format!("\n\n{text}\n\n"), 2)
            }
            (Some(above), None) => (self.end_of(above)..self.end_of(above), format!("\n\n{text}"), 2),
            (None, Some(below)) => (0..self.start_of(below), format!("{text}\n\n"), 0),
            (None, None) => (0..0, text.to_string(), 0),
        };
        let after = Selection::caret(range.start + inside + text.len());
        self.replace(range, &new, after, Doing::Other, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pictures_are_read_and_written() {
        let of = |text: &str| Shown::read(text).unwrap();
        let plain = of("![a b](x/y.png \"t\")");
        assert_eq!((plain.address.as_str(), plain.alt.as_str(), plain.title.as_str()), ("x/y.png", "a b", "t"));
        assert_eq!(plain.write(), "![a b](x/y.png \"t\")");
        let wide = Shown { width: Some("300".into()), align: Some("center".into()), alt: "\"q\"".into(), ..plain };
        let tag = wide.write();
        assert_eq!(tag, "<img src=\"x/y.png\" alt=\"&quot;q&quot;\" title=\"t\" width=\"300\" data-align=\"center\">");
        assert_eq!(of(&tag), wide);
        let other = of("<img width=50% src='a.png' class = x loading/>");
        assert_eq!((other.width.as_deref(), other.others.len()), (Some("50%"), 2));
        assert_eq!(other.write(), "<img src=\"a.png\" width=\"50%\" class=\"x\" loading=\"\">");
        assert_eq!(of("![](<a b.png>)").address, "a b.png");
        // What was read is written the same, whatever stands in it.
        for text in [
            "![a [b](c) d](e.png)",
            "![a \\] b](Папка/в%20скобках%281%29.png \"say \\\"hi\\\"\")",
            "![](a.png \"it's\")",
        ] {
            assert_eq!(of(text).write(), text);
        }
        assert_eq!(of("![](<a b.png> 'c d')").write(), "![](a%20b.png \"c d\")");
        assert_eq!(of("![](a.png (c))").title, "c");
        let typed = Shown { address: "a (1.png".into(), alt: "1] да".into(), ..Shown::default() };
        assert_eq!(typed.write(), "![1\\] да](a%20%281.png)");
        assert_eq!(Shown::read("text"), None);
    }

    #[test]
    fn links_hold_whatever_is_in_them() {
        assert_eq!(bracketed("a [b] c"), "a [b] c");
        assert_eq!(bracketed("a] [b"), "a\\] \\[b");
        assert_eq!(bracketed("a\\] b"), "a\\] b");
        assert_eq!(bracketed("a\\"), "a\\\\");
        assert_eq!(parenthesed("https://a.b/Лист_(1)"), "https://a.b/Лист_(1)");
        assert_eq!(parenthesed("https://a.b/x)"), "https://a.b/x%29");
    }

    #[test]
    fn paths_become_addresses() {
        #[cfg(windows)]
        {
            let folder = Path::new(r"C:\notes");
            assert_eq!(written(Path::new(r"C:\notes\a b\c(1).png"), Some(folder)), "a%20b/c%281%29.png");
            assert_eq!(written(Path::new(r"D:\p\50%.png"), Some(folder)), "D:/p/50%25.png");
        }
        let folder = Path::new("/notes");
        assert_eq!(written(Path::new("/notes/a b/c(1).png"), Some(folder)), "a%20b/c%281%29.png");
        assert_eq!(written(Path::new("/p/50%.png"), Some(folder)), "/p/50%25.png");
    }

    #[test]
    fn the_same_picture_is_kept_once() {
        let dir = tempfile::tempdir().unwrap();
        let keep = Keep {
            to: PictureTo::Folder,
            folder: dir.path().join("assets"),
            beside: Some(dir.path().to_path_buf()),
            script: String::new(),
        };
        let one = || Source::Data(ImageFormat::Png, vec![1, 2, 3]);
        let (first, second) = (keep.address(one()).unwrap(), keep.address(one()).unwrap());
        assert_eq!(first, second);
        assert!(first.0.starts_with("assets/image-") && first.0.ends_with(".png"), "{first:?}");
        // Another picture with a name that is taken gets a name of its own.
        for content in [b"a", b"b"] {
            std::fs::write(dir.path().join("p.png"), content).unwrap();
            keep.address(Source::File(dir.path().join("p.png"))).unwrap();
        }
        assert_eq!(std::fs::read_dir(dir.path().join("assets")).unwrap().count(), 3);
    }
}
