//! Reading files for the window. The beginning of a large one is there at once and can be read; the whole takes its place a
//! little later. What a Markdown text consists of is found out here too, on the thread that reads it: the first picture of
//! it is the finished one.

use std::{
    io,
    path::Path,
    sync::Arc,
    time::{Duration, Instant},
};

use bolttext_core::{
    Charset,
    buffer::Lines as _,
    file::{self, Opened, OpenedText},
    markdown::{self, Syntax},
    syntax::Language,
};

/// A larger Markdown text is shown as it is written until it is known what it consists of.
const MOST_MARKDOWN: usize = 32 << 20;

/// What comes from the thread that reads.
pub enum Part {
    /// The first pages of a large file. The whole follows.
    Beginning(OpenedText),
    Whole(io::Result<Opened>),
}

pub type Parts = async_channel::Receiver<Part>;

/// How a file is to be read.
#[derive(Clone, Default)]
pub struct Ways {
    /// The person said how it is written.
    pub charset: Option<Charset>,
    /// The country of the system, see `Charset::detect`.
    pub home: Option<String>,
    /// An encoding the file does not tell itself may be guessed.
    pub guess: bool,
    /// What else than plain Markdown the texts are read with.
    pub syntax: Syntax,
}

/// Reads a file from its beginning to its end.
pub fn whole(path: &Path, ways: &Ways) -> io::Result<Opened> {
    let mut opened = file::open(path, ways.charset, ways.home.as_deref())?;
    if ways.charset.is_none() && !ways.guess && is_guessed(&opened) {
        opened = file::open(path, Some(Charset::UTF8), ways.home.as_deref())?;
    }
    if let Opened::Text(text) = &mut opened {
        look_through(path, text, ways.syntax);
    }
    Ok(opened)
}

/// Reads a file and tells of its beginning as soon as that is there, if the rest takes its time.
pub fn in_parts(path: &Path, ways: &Ways, tell: &async_channel::Sender<Part>) {
    // One that was guessed is not shown before all of it was looked at.
    if let Some(mut text) = file::beginning(path, ways.charset) {
        look_through(path, &mut text, ways.syntax);
        let _ = tell.try_send(Part::Beginning(text));
    }
    let _ = tell.try_send(Part::Whole(whole(path, ways)));
}

pub fn is_guessed(opened: &Opened) -> bool {
    matches!(opened, Opened::Text(text) if !text.charset.is_utf8() && !text.charset.bom)
}

/// Finds out what a Markdown text consists of.
fn look_through(path: &Path, text: &mut OpenedText, syntax: Syntax) {
    if text.rope.len() > MOST_MARKDOWN {
        return;
    }
    let first = if text.rope.line_range(0).len() < 512 { text.rope.line_text(0) } else { "".into() };
    if Language::of_file(Some(path), &first).is_markdown() {
        let doc = markdown::parse_with(&text.rope.to_string(), syntax);
        text.markdown = Some((syntax, Arc::new(doc)));
    }
}

/// The next part, if it comes within this time. The window waits for it: that is for its first picture only.
pub fn wait(parts: &Parts, most: Duration) -> Option<Part> {
    let until = Instant::now() + most;
    loop {
        match parts.try_recv() {
            Ok(part) => return Some(part),
            Err(async_channel::TryRecvError::Closed) => return None,
            Err(async_channel::TryRecvError::Empty) if Instant::now() >= until => return None,
            Err(async_channel::TryRecvError::Empty) => std::thread::sleep(Duration::from_micros(300)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parts(path: &Path, ways: &Ways) -> (Option<OpenedText>, io::Result<Opened>) {
        let (tell, hear) = async_channel::unbounded();
        in_parts(path, ways, &tell);
        match hear.try_recv() {
            Ok(Part::Beginning(text)) => {
                let Ok(Part::Whole(whole)) = hear.try_recv() else { panic!("the whole follows") };
                (Some(text), whole)
            }
            Ok(Part::Whole(whole)) => (None, whole),
            Err(_) => panic!("something comes"),
        }
    }

    #[test]
    fn a_large_text_begins_as_it_goes_on() {
        let dir = tempfile::tempdir().unwrap();
        let ways = Ways { guess: true, ..Ways::default() };
        for end in ["\n", "\r\n"] {
            let path = dir.path().join("a.md");
            let text =
                format!("# Заголовок{end}{end}Текст с **разметкой** и [ссылкой](b.md).{end}{end}").repeat(90_000);
            std::fs::write(&path, &text).unwrap();
            let (beginning, whole) = parts(&path, &ways);
            let (beginning, Ok(Opened::Text(whole))) = (beginning.unwrap(), whole) else { panic!("this is text") };
            assert_eq!((beginning.charset, beginning.ending), (whole.charset, whole.ending));
            assert_eq!(beginning.stamp, whole.stamp);
            assert!(beginning.rope.len() > 100_000 && beginning.rope.len() < whole.rope.len() / 4);
            assert!(whole.rope.slice(..beginning.rope.len()) == beginning.rope.slice(..));
            let count = |text: &OpenedText| text.markdown.as_ref().unwrap().1.headings.len();
            assert_eq!(count(&whole), 90_000);
            assert!(count(&beginning) > 1000);
        }
    }

    #[test]
    fn a_small_text_comes_as_a_whole() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.txt");
        std::fs::write(&path, "text").unwrap();
        assert!(matches!(parts(&path, &Ways::default()), (None, Ok(Opened::Text(_)))));
        assert!(matches!(parts(&dir.path().join("none"), &Ways::default()), (None, Err(_))));
    }

    #[test]
    fn letters_that_have_to_be_guessed_are_not_shown_before() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.log");
        std::fs::write(&path, b"\xCF\xF0\xE8\xE2\xE5\xF2, \xEC\xE8\xF0!\r\n".repeat(400_000)).unwrap();
        let ways = Ways { home: Some("ru".into()), guess: true, ..Ways::default() };
        let (beginning, whole) = parts(&path, &ways);
        assert!(beginning.is_none());
        assert!(matches!(whole, Ok(Opened::Text(text)) if text.charset.name() == "Windows-1251"));
    }
}
