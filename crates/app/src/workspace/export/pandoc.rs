//! Pandoc knows every other format. It is a program of its own that the person may have or not.

use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    process::Command,
    time::Duration,
};

use letterpin_core::{file, from_html, html};

use super::make::{Temporary, Text};
use crate::{i18n::t, win::run};

pub const HOME: &str = "https://pandoc.org/installing.html";
const MOST: Duration = Duration::from_secs(180);

/// A format to write: its name for Pandoc, its name for the person, the ending of its files.
pub struct Format {
    pub id: &'static str,
    pub title: &'static str,
    pub ending: &'static str,
}

const fn format(id: &'static str, title: &'static str, ending: &'static str) -> Format {
    Format { id, title, ending }
}

pub const FORMATS: &[Format] = &[
    format("docx", "Word", "docx"),
    format("odt", "OpenDocument", "odt"),
    format("rtf", "RTF", "rtf"),
    format("epub", "EPUB", "epub"),
    format("latex", "LaTeX", "tex"),
    format("rst", "reStructuredText", "rst"),
    format("org", "Org", "org"),
    format("mediawiki", "MediaWiki", "wiki"),
    format("textile", "Textile", "textile"),
];

pub fn format_of(id: &str) -> &'static Format {
    FORMATS.iter().find(|f| f.id == id).unwrap_or(&FORMATS[0])
}

/// The endings that can be read, and what Pandoc calls them. HTML is read without it.
pub const READS: &[(&str, &str)] = &[
    ("html", "html"),
    ("htm", "html"),
    ("docx", "docx"),
    ("odt", "odt"),
    ("rtf", "rtf"),
    ("epub", "epub"),
    ("tex", "latex"),
    ("latex", "latex"),
    ("ltx", "latex"),
    ("rst", "rst"),
    ("rest", "rst"),
    ("org", "org"),
    ("wiki", "mediawiki"),
    ("dokuwiki", "dokuwiki"),
    ("textile", "textile"),
    ("opml", "opml"),
];

pub fn reads(path: &Path) -> Option<&'static str> {
    let ending = path.extension()?.to_string_lossy().to_lowercase();
    READS.iter().find(|(e, _)| *e == ending).map(|(_, format)| *format)
}

/// Where Pandoc is: as the settings say, on the PATH, or where its installer puts it.
pub fn find(chosen: &str) -> Option<PathBuf> {
    let chosen = chosen.trim().trim_matches('"');
    if !chosen.is_empty() {
        let path = PathBuf::from(chosen);
        return if path.is_dir() {
            Some(path.join("pandoc.exe")).filter(|p| p.is_file())
        } else {
            Some(path).filter(|p| p.is_file())
        };
    }
    let on_path =
        std::env::var_os("PATH").map(|all| std::env::split_paths(&all).collect::<Vec<_>>()).unwrap_or_default();
    let usual =
        ["LOCALAPPDATA", "ProgramFiles"].into_iter().filter_map(std::env::var_os).map(|f| Path::new(&f).join("Pandoc"));
    on_path.into_iter().chain(usual).map(|folder| folder.join("pandoc.exe")).find(|exe| exe.is_file())
}

/// The formats of `pandoc --list-output-formats`, one a line.
pub fn formats_in(list: &str) -> HashSet<&str> {
    list.lines().map(str::trim).filter(|l| !l.is_empty() && !l.contains(' ')).collect()
}

/// Those of our formats this Pandoc writes. One that does not answer is thought to know them all.
pub fn writes(pandoc: &Path) -> Vec<&'static Format> {
    let asked = run::unseen(Command::new(pandoc).arg("--list-output-formats"), b"", Duration::from_secs(10));
    let list = asked.map(|e| String::from_utf8_lossy(&e.output).into_owned()).unwrap_or_default();
    let known = formats_in(&list);
    FORMATS.iter().filter(|f| known.is_empty() || known.contains(f.id)).collect()
}

/// Writes the text in another format. What Pandoc has to say about it comes back, five lines at most.
pub fn write(pandoc: &Path, text: &Text, format: &Format, to: &Path) -> Result<String, String> {
    let on = |on: bool| if on { '+' } else { '-' };
    let marks = text.marks;
    let (source, reads) = match text.language {
        None => {
            let reads = format!(
                "gfm+yaml_metadata_block+bracketed_spans{}footnotes{}tex_math_dollars{}alerts{}raw_html{4}superscript{4}subscript",
                on(marks.footnotes),
                on(marks.math),
                on(marks.alerts),
                on(marks.html),
                on(marks.sub_sup),
            );
            (html::for_pandoc(&text.text, &marks), reads)
        }
        Some(language) => {
            let fence = "`".repeat(text.text.split(|c| c != '`').map(str::len).max().unwrap_or(0).max(2) + 1);
            let name = language.name().to_lowercase().replace(' ', "-");
            ((format!("{fence}{name}\n{}\n{fence}\n", text.text), false), "gfm".into())
        }
    };
    let (source, toc) = source;
    let made = Temporary::new().map_err(|e| e.to_string())?;
    let file = made.0.join(format!("text.{}", format.ending));
    let mut command = Command::new(pandoc);
    command.args(["-f", &reads, "-t", format.id, "-s", "--wrap=preserve", "-o"]).arg(&file);
    if toc {
        command.arg("--toc");
    }
    if format.id == "epub" {
        // A book without a name is no book.
        command.args(["-M", &format!("title={}", text.title)]);
    }
    if let Some(folder) = text.path.as_deref().and_then(Path::parent) {
        command.arg("--resource-path").arg(folder).current_dir(folder);
    }
    let ended = run::unseen(&mut command, source.as_bytes(), MOST).map_err(|e| failed(&e.to_string()))?;
    let said = ended.errors.lines().filter(|l| !l.trim().is_empty()).take(5).collect::<Vec<_>>().join("\n");
    match std::fs::read(&file) {
        Ok(bytes) if ended.good => {
            file::write_whole(to, &bytes)
                .map_err(|e| format!("{}: {e}", t("Couldn’t save", "Не удалось сохранить")))?;
            Ok(said)
        }
        _ => Err(failed(&said)),
    }
}

fn failed(why: &str) -> String {
    let said = t("Pandoc could not do it", "Pandoc не справился");
    if why.trim().is_empty() { said.into() } else { format!("{said}: {}", why.trim()) }
}

/// A file of another format as Markdown. Pictures out of it go into `media`.
pub fn read(pandoc: Option<&Path>, path: &Path, media: &Path) -> Result<String, String> {
    let Some(format) = reads(path) else {
        return Err(t("This kind of file can’t be imported", "Файлы такого вида не импортируются").into());
    };
    if format == "html" {
        let home = crate::i18n::home();
        return match file::open(path, None, home.as_deref()) {
            Ok(file::Opened::Text(opened)) => Ok(from_html::markdown(&opened.rope.to_string())),
            Ok(_) => Err(t("This file is not text", "Этот файл не текстовый").into()),
            Err(error) => Err(format!("{}: {error}", t("Couldn’t open", "Не удалось открыть"))),
        };
    }
    let pandoc = pandoc.ok_or_else(|| missing().to_string())?;
    let mut command = Command::new(pandoc);
    command.args(["-f", format, "-t", "gfm+tex_math_dollars-tex_math_gfm", "--wrap=none"]);
    command.arg(format!("--extract-media={}", media.display())).arg(path);
    if let Some(folder) = path.parent() {
        command.current_dir(folder);
    }
    let ended = run::unseen(&mut command, b"", MOST).map_err(|e| failed(&e.to_string()))?;
    if !ended.good {
        return Err(failed(&ended.errors.lines().take(5).collect::<Vec<_>>().join("\n")));
    }
    Ok(String::from_utf8_lossy(&ended.output).replace("\r\n", "\n").trim_end().to_string())
}

pub fn missing() -> &'static str {
    t(
        "For this Letterpin needs Pandoc, a free converter of documents, and it is not on this computer. Install it from the address below, or show where it is in the settings.",
        "Для этого нужен Pandoc — бесплатный конвертер документов, а на этом компьютере его нет. Установите его по адресу ниже или укажите в настройках, где он лежит.",
    )
}

#[cfg(test)]
mod tests {
    use super::{super::make::sample, *};

    #[test]
    fn the_list_of_formats_is_read() {
        let known = formats_in("asciidoc\r\ndocx\r\n  odt \n\nsome words of warning\n");
        assert_eq!(known, HashSet::from(["asciidoc", "docx", "odt"]));
        assert!(formats_in("").is_empty());
        assert_eq!(reads(Path::new("a/B.DOCX")), Some("docx"));
        assert_eq!(
            (reads(Path::new("b.rest")), reads(Path::new("c.md")), reads(Path::new("d"))),
            (Some("rst"), None, None)
        );
    }

    #[test]
    fn a_path_that_leads_nowhere_is_no_pandoc() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(find(&dir.path().display().to_string()), None);
        std::fs::write(dir.path().join("pandoc.exe"), "").unwrap();
        let exe = dir.path().join("pandoc.exe");
        assert_eq!(find(&dir.path().display().to_string()), Some(exe.clone()));
        assert_eq!(find(&format!("\"{}\"", exe.display())), Some(exe));
    }

    #[test]
    fn html_is_read_without_pandoc() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a.html");
        std::fs::write(&file, "<h1>Привет</h1><p>и <b>пока</b></p>").unwrap();
        assert_eq!(read(None, &file, dir.path()).unwrap(), "# Привет\n\nи **пока**");
        assert!(read(None, &dir.path().join("a.docx"), dir.path()).unwrap_err().contains("Pandoc"));
        assert!(read(None, &dir.path().join("a.png"), dir.path()).is_err());
    }

    /// Only where Pandoc is installed: there and back in every format.
    #[test]
    fn pandoc_writes_and_reads() {
        let Some(pandoc) = find("") else { return };
        let dir = tempfile::tempdir().unwrap();
        let text =
            "---\nauthor: x\n---\n# Привет\n\nТекст ==с== **жирным**[^1] и $x^2$.\n\n- [x] a\n- b\n\n[^1]: Сноска";
        let text = Text { path: Some(dir.path().join("a.md")), ..sample(text) };
        let formats = writes(&pandoc);
        assert!(formats.len() > 5);
        for format in formats {
            let to = dir.path().join(format!("a.{}", format.ending));
            write(&pandoc, &text, format, &to).unwrap_or_else(|why| panic!("{}: {why}", format.id));
            if reads(&to).is_some() {
                let back = read(Some(&pandoc), &to, &dir.path().join("media")).unwrap();
                assert!(
                    back.contains("Привет") && back.contains("**жирным**") && !back.contains("=="),
                    "{}: {back}",
                    format.id
                );
            }
        }
    }
}
