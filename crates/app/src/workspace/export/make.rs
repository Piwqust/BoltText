//! The work behind the dialog, done on another thread: pages, PDF, paper.

use std::{
    path::{Path, PathBuf},
    process::Command,
    time::Duration,
};

use letterpin_core::{
    file,
    html::{self, Body, Marks},
    syntax::Language,
};

use super::{What, choices::Choices};
use crate::{
    i18n::t,
    win::{self, run},
};

/// A text on its way out of the program.
#[derive(Clone)]
pub struct Text {
    pub title: String,
    pub text: String,
    /// Where it lies, if it does.
    pub path: Option<PathBuf>,
    /// Nothing: Markdown.
    pub language: Option<Language>,
    pub marks: Marks,
    pub alerts: [String; 5],
    pub css: String,
}

impl Text {
    fn folder(&self) -> Option<PathBuf> {
        self.path.as_deref().and_then(Path::parent).map(Path::to_path_buf)
    }

    /// The whole page as one file.
    pub fn page(&self, choices: &Choices, what: What) -> String {
        let page = choices.page(self.title.clone(), self.css.clone(), what);
        if let Some(language) = self.language {
            return html::code_page(&self.text, language, &page);
        }
        let body = Body {
            marks: self.marks,
            front_matter: choices.front_matter,
            numbers: choices.numbers,
            breaks: choices.breaks,
            contents: Some(choices.contents()),
            folder: self.folder(),
            pictures_inside: choices.pictures_inside || what != What::Html,
            alerts: self.alerts.clone(),
            ..Body::default()
        };
        html::page(&self.text, &body, &page)
    }

    /// The page for a browser that is to print it. It may load nothing from anywhere, or whoever sent the text would learn
    /// that it was printed: images from afar are only frames in the editor, too.
    fn sheet(&self, choices: &Choices, what: What) -> String {
        const RULE: &str = "default-src 'none'; base-uri 'none'; form-action 'none'; img-src data:; font-src data:; \
                            style-src 'unsafe-inline'; script-src 'unsafe-inline'";
        // Every rule counts: scripts are held back by the one the page has already.
        let rule = format!("<meta http-equiv=\"Content-Security-Policy\" content=\"{RULE}\">\n<title>");
        self.page(choices, what).replacen("<title>", &rule, 1)
    }
}

fn unwritten(error: impl std::fmt::Display) -> String {
    format!("{}: {error}", t("Couldn’t save", "Не удалось сохранить"))
}

pub fn write_html(text: &Text, choices: &Choices, to: &Path) -> Result<(), String> {
    file::write_whole(to, text.page(choices, What::Html).as_bytes()).map_err(unwritten)
}

/// A browser prints the page into a file. It runs unseen, with a profile of its own that is thrown away afterwards.
pub fn write_pdf(text: &Text, choices: &Choices, to: &Path) -> Result<(), String> {
    let Some(browser) = run::chromium() else {
        return Err(t(
            "Making a PDF needs Chrome, Edge, Chromium, Brave or Vivaldi, and none of them is installed. Export to HTML and print that page to PDF in any browser.",
            "PDF делает Chrome, Edge, Chromium, Brave или Vivaldi, а на этом компьютере нет ни одного из них. Экспортируйте в HTML и напечатайте страницу в PDF из любого браузера.",
        )
        .into());
    };
    let folder = Temporary::new(&run::room(&browser)).map_err(unwritten)?;
    let (page, pdf) = (folder.0.join("page.html"), folder.0.join("page.pdf"));
    std::fs::write(&page, text.sheet(choices, What::Pdf)).map_err(unwritten)?;
    let mut command = Command::new(browser);
    command
        .args(["--headless=new", "--disable-gpu", "--no-first-run", "--no-default-browser-check"])
        .args([
            "--disable-extensions",
            "--disable-sync",
            "--disable-background-networking",
            "--disable-component-update",
            // No name of a computer leads anywhere.
            "--host-resolver-rules=MAP * ~NOTFOUND",
        ])
        .arg(format!("--user-data-dir={}", folder.0.join("profile").display()))
        .args(["--no-pdf-header-footer", "--generate-pdf-document-outline"])
        .arg(format!("--print-to-pdf={}", pdf.display()))
        .arg(html::file_address(&page));
    let ended = run::unseen(&mut command, b"", Duration::from_secs(120)).map_err(unwritten)?;
    match std::fs::read(&pdf) {
        Ok(bytes) if bytes.starts_with(b"%PDF") => file::write_whole(to, &bytes).map_err(unwritten),
        _ => {
            let why = ended.errors.lines().rfind(|l| !l.trim().is_empty()).unwrap_or_default().trim().to_string();
            let said = t("The browser could not make the PDF", "Браузер не смог сделать PDF");
            Err(if why.is_empty() { said.into() } else { format!("{said}: {why}") })
        }
    }
}

/// The page for the printer: a file that asks the browser to print it as soon as it is open.
pub fn write_print(text: &Text, choices: &Choices) -> Result<PathBuf, String> {
    let folder = run::browser().map_or_else(win::scratch, |browser| browser.room()).join("Letterpin print");
    std::fs::create_dir_all(&folder).map_err(unwritten)?;
    // Pages that were printed long ago.
    for entry in std::fs::read_dir(&folder).into_iter().flatten().flatten() {
        let age = entry.metadata().and_then(|m| m.modified()).ok().and_then(|m| m.elapsed().ok());
        if age.is_some_and(|age| age > Duration::from_secs(24 * 3600)) {
            let _ = std::fs::remove_file(entry.path());
        }
    }
    let file = folder.join(format!("{}-{}.html", std::process::id(), number()));
    std::fs::write(&file, text.sheet(choices, What::Print)).map_err(unwritten)?;
    Ok(file)
}

fn number() -> usize {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static NEXT: AtomicUsize = AtomicUsize::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

/// A folder that is gone when nobody needs it any more.
pub struct Temporary(pub PathBuf);

impl Temporary {
    pub fn new(place: &Path) -> std::io::Result<Self> {
        let folder = place.join(format!("letterpin-export-{}-{}", std::process::id(), number()));
        std::fs::create_dir_all(&folder)?;
        Ok(Self(folder))
    }
}

impl Drop for Temporary {
    fn drop(&mut self) {
        // A browser lets go of its files a moment after it has ended.
        for _ in 0..20 {
            if std::fs::remove_dir_all(&self.0).is_ok() || !self.0.exists() {
                return;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }
}

#[cfg(test)]
pub fn sample(text: &str) -> Text {
    Text {
        title: "Проба".into(),
        text: text.into(),
        path: None,
        language: None,
        marks: Marks::default(),
        alerts: Body::default().alerts,
        css: String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_is_built_from_what_was_chosen() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("a.png"), [1, 2, 3]).unwrap();
        let text = Text {
            path: Some(dir.path().join("text.md")),
            css: "p { color: teal }".into(),
            ..sample("---\nx: 1\n---\n# A\n\n[TOC]\n\n## B\n\n![](a.png)\n\none\ntwo")
        };
        let choices =
            Choices { numbers: true, contents_title: Some("Что внутри".into()), ..Choices::default() };
        let page = text.page(&choices, What::Html);
        assert!(page.contains("Что внутри") && page.contains("<span class=\"number\">1.</span> B"), "{page}");
        assert!(page.contains("data:image/png") && page.contains("p { color: teal }") && page.contains("one<br />"));
        assert!(!page.contains("@page") && !page.contains("x: 1") && page.contains("<title>Проба</title>"));

        let choices = Choices { front_matter: true, footer: ["".into(), "{page}".into(), "".into()], ..choices };
        let page = text.page(&choices, What::Pdf);
        assert!(page.contains("@page { size: 210mm 297mm;") && page.contains("counter(page)"), "{page}");
        assert!(page.contains("data:image/png") && page.contains("class=\"front\""));
        assert!(!page.contains("print, 100") && text.page(&choices, What::Print).contains("setTimeout(print, 100)"));
    }

    #[test]
    fn code_is_exported_as_code() {
        let text = Text { language: Some(Language::by_word("rust")), ..sample("let a = 1;") };
        let page = text.page(&Choices::default(), What::Html);
        assert!(page.contains("<span class=\"k\">let</span>"), "{page}");
    }

    #[test]
    fn the_page_for_the_printer_is_a_file() {
        let file = write_print(&sample("# A"), &Choices::default()).unwrap();
        let page = std::fs::read_to_string(&file).unwrap();
        std::fs::remove_file(&file).unwrap();
        assert!(page.contains("<h1 id=\"a\">A</h1>") && page.contains("setTimeout(print"));
        // The rule stands before anything it is about.
        let rule = page.find("default-src 'none'").expect("nothing is loaded from anywhere");
        assert!(rule < page.find("<style>").unwrap() && rule < page.find("<body>").unwrap());
    }

    /// Starts Edge or Chrome, unseen: `cargo test -- --ignored browser`.
    #[test]
    #[ignore = "starts a browser"]
    fn a_browser_makes_a_pdf() {
        let dir = tempfile::tempdir().unwrap();
        let to = std::env::var_os("PDF").map_or(dir.path().join("a.pdf"), PathBuf::from);
        let text = std::env::var_os("TEXT").map(PathBuf::from);
        let sample = Text {
            path: text.clone(),
            ..sample(&text.map_or("# A".into(), |file| std::fs::read_to_string(file).unwrap()))
        };
        let style = match std::env::var("STYLE").as_deref() {
            Ok("book") => super::super::choices::Style::Book,
            Ok("compact") => super::super::choices::Style::Compact,
            _ => Default::default(),
        };
        let choices = Choices {
            style,
            header: ["{title}".into(), String::new(), "{date}".into()],
            footer: [String::new(), "{page} / {pages}".into(), String::new()],
            running_line: true,
            ..Choices::default()
        };
        write_pdf(&sample, &choices, &to).unwrap();
        assert!(std::fs::read(&to).unwrap().starts_with(b"%PDF"));
    }
}
