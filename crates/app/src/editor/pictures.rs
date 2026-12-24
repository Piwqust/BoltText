//! Pictures that come into a text: pasted, dropped, chosen. Where they are kept is for the person to say.

use std::{
    hash::{DefaultHasher, Hash as _, Hasher as _},
    ops::Range,
    path::{Path, PathBuf},
    process::Command,
};

use folio_core::{
    Selection,
    buffer::{Doing, Lines as _},
    kinds::FileKind,
};
use gpui_kit::{AppContext as _, Context, ImageFormat};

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
    pub width: Option<u32>,
    /// "left", "center" or "right".
    pub align: Option<String>,
}

/// An attribute of a tag.
fn attribute(tag: &str, name: &str) -> Option<String> {
    let mut from = 0;
    while let Some(at) = tag[from..].find(name).map(|at| from + at) {
        from = at + name.len();
        let own = tag[..at].ends_with(char::is_whitespace);
        let Some(rest) = tag[from..].trim_start().strip_prefix('=').filter(|_| own) else { continue };
        let rest = rest.trim_start();
        let value = match rest.chars().next() {
            Some(quote @ ('"' | '\'')) => rest[1..].split(quote).next()?,
            _ => rest.split(|c: char| c.is_whitespace() || c == '>').next()?,
        };
        let plain = value.replace("&quot;", "\"").replace("&lt;", "<").replace("&gt;", ">").replace("&amp;", "&");
        return Some(plain);
    }
    None
}

impl Shown {
    /// Reads `![alt](address "title")` or `<img src="…">`.
    pub fn read(text: &str) -> Option<Self> {
        let text = text.trim();
        if text.starts_with("<img") {
            let width = attribute(text, "width").and_then(|w| w.trim_end_matches("px").parse().ok());
            return Some(Self {
                address: attribute(text, "src")?,
                alt: attribute(text, "alt").unwrap_or_default(),
                title: attribute(text, "title").unwrap_or_default(),
                width,
                align: attribute(text, "data-align").or_else(|| attribute(text, "align")),
            });
        }
        let (alt, rest) = text.strip_prefix("![")?.split_once("](")?;
        let rest = rest.strip_suffix(')')?.trim();
        let (address, title) = match rest.find([' ', '\t']).filter(|_| !rest.starts_with('<')) {
            Some(at) => (&rest[..at], rest[at..].trim().trim_matches(['"', '\''])),
            None => (rest.trim_start_matches('<').trim_end_matches('>'), ""),
        };
        Some(Self { address: address.into(), alt: alt.into(), title: title.into(), ..Self::default() })
    }

    /// In Markdown as long as that can say it all.
    pub fn write(&self) -> String {
        if self.width.is_none() && self.align.is_none() {
            let title = if self.title.is_empty() { String::new() } else { format!(" \"{}\"", self.title) };
            return format!("![{}]({}{title})", self.alt, encoded(&self.address));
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
        if let Some(width) = self.width {
            put("width", &width.to_string());
        }
        if let Some(align) = &self.align {
            put("data-align", align);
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
    encoded(&short.to_string_lossy().replace('\\', "/").replace('%', "%25").replace('#', "%23"))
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
            format!("{}: {error}", t("Couldn’t save the picture", "Не удалось сохранить картинку"))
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
        let mut command = Command::new("powershell");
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
    let said = t("The picture was not sent", "Картинка не отправлена");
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
        let wide = Shown { width: Some(300), align: Some("center".into()), alt: "\"q\"".into(), ..plain };
        let tag = wide.write();
        assert_eq!(tag, "<img src=\"x/y.png\" alt=\"&quot;q&quot;\" title=\"t\" width=\"300\" data-align=\"center\">");
        assert_eq!(of(&tag), wide);
        assert_eq!(of("<img width=40 src='a.png'/>").width, Some(40));
        assert_eq!(of("![](<a b.png>)").address, "a b.png");
        assert_eq!(Shown::read("text"), None);
    }

    #[test]
    fn paths_become_addresses() {
        let folder = Path::new(r"C:\notes");
        assert_eq!(written(Path::new(r"C:\notes\a b\c(1).png"), Some(folder)), "a%20b/c%281%29.png");
        assert_eq!(written(Path::new(r"D:\p\50%.png"), Some(folder)), "D:/p/50%25.png");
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
