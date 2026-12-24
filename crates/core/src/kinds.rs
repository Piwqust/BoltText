//! What a file is, by its name: which icon it gets and whether it is worth opening as text.

use std::path::Path;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FileKind {
    Markdown,
    Code,
    Data,
    Text,
    Image,
    Other,
}

pub const MARKDOWN: &[&str] = &["md", "markdown", "mdown", "mkd", "mkdn", "mdwn", "mdx", "rmd", "qmd", "mdc"];
const IMAGES: &[&str] = &["png", "jpg", "jpeg", "gif", "webp", "bmp", "ico", "svg", "avif", "tif", "tiff"];
const DATA: &[&str] = &[
    "json",
    "jsonc",
    "json5",
    "jsonl",
    "yaml",
    "yml",
    "toml",
    "xml",
    "ini",
    "cfg",
    "conf",
    "csv",
    "tsv",
    "env",
    "lock",
    "properties",
    "plist",
    "reg",
];
const TEXT: &[&str] =
    &["txt", "log", "rtf", "tex", "rst", "adoc", "org", "nfo", "srt", "vtt", "ass", "sub", "diz", "me"];
const OTHER: &[&str] = &[
    "exe", "dll", "zip", "rar", "7z", "gz", "xz", "iso", "msi", "pdf", "doc", "docx", "xls", "xlsx", "ppt", "pptx",
    "mp3", "mp4", "mkv", "avi", "mov", "wav", "flac", "ogg", "ttf", "otf", "woff", "woff2", "bin", "dat", "db",
    "sqlite", "pdb", "obj", "lib", "o", "a", "so", "class", "jar", "psd", "ai", "aep", "blend", "fbx", "glb",
];

impl FileKind {
    pub fn of(path: &Path) -> Self {
        let extension = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        let is = |list: &[&str]| list.contains(&extension.as_str());
        if is(MARKDOWN) {
            Self::Markdown
        } else if is(IMAGES) {
            Self::Image
        } else if is(DATA) {
            Self::Data
        } else if is(TEXT) || extension.is_empty() {
            Self::Text
        } else if is(OTHER) {
            Self::Other
        } else {
            Self::Code
        }
    }
}
