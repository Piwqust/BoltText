//! Mistakes in spelling. Only the lines on the screen are looked at, each once, and the speller of Windows does it on
//! a thread of its own.

use std::{collections::HashSet, time::Duration};

use gpui_kit::Global;
use letterpin_spell::Speller;

use super::{layout::Rect, *};

/// One speller for all texts, and the languages it speaks.
struct Voice(Speller, Vec<String>);

impl Global for Voice {}

type Mistakes = Rc<Vec<Range<usize>>>;

pub(super) struct Spelling {
    /// By what the line says.
    known: HashMap<u64, Mistakes>,
    asked: HashSet<u64>,
    tell: async_channel::Sender<(u64, Vec<Range<usize>>)>,
    _hear: Task<()>,
}

/// More lines than this are not remembered.
const MOST_KNOWN: usize = 20_000;

fn speller(cx: &mut App) -> Speller {
    // None at all are those of Windows.
    let languages = cx.global::<Settings>().spelling_languages.clone();
    if let Some(Voice(speller, spoken)) = cx.try_global::<Voice>() {
        let speller = speller.clone();
        if *spoken != languages {
            speller.speak(languages.clone());
            cx.set_global(Voice(speller.clone(), languages));
        }
        return speller;
    }
    let speller = Speller::new(languages.clone());
    cx.set_global(Voice(speller.clone(), languages));
    speller
}

/// The words of a line of Markdown that are meant to be read. The rest is blanks, so that every place stays where it
/// is.
fn prose(text: &str, start: usize, line: &markdown::Line, inlines: &[markdown::Inline]) -> String {
    let words = matches!(line.kind, LineKind::Text | LineKind::Heading(_) | LineKind::Table { .. });
    let mut bytes = text.as_bytes().to_vec();
    let mut blank = |range: Range<usize>| {
        let len = bytes.len();
        bytes[range.start.min(len)..range.end.min(len)].fill(b' ');
    };
    if !words {
        blank(0..text.len());
    }
    blank(0..line.body as usize);
    for inline in inlines {
        let (from, to) = (inline.range.start.saturating_sub(start), inline.range.end.saturating_sub(start));
        match inline.kind {
            InlineKind::Strong
            | InlineKind::Emphasis
            | InlineKind::Strike
            | InlineKind::Link(_)
            | InlineKind::Highlight
            | InlineKind::Underline
            | InlineKind::Small
            | InlineKind::Span { .. }
            | InlineKind::Plain => {
                blank(from..from + inline.open);
                blank(to.saturating_sub(inline.close)..to);
            }
            _ => blank(from..to),
        }
    }
    String::from_utf8(bytes).unwrap_or_default()
}

impl Editor {
    fn prose_of(&self, line: usize) -> Option<(usize, String)> {
        let range = self.rope().line_range(line);
        if range.len() > LONG_LINE {
            return None;
        }
        let text = self.rope().line_text(line);
        let text = match &self.doc {
            Some(doc) => prose(&text, range.start, &doc.line(line), doc.inlines(line)),
            None => text.into_owned(),
        };
        Some((range.start, text))
    }

    fn is_spelled(&self, cx: &App) -> bool {
        cx.global::<Settings>().spelling && !self.reading && (self.is_markdown() || self.language.is_plain())
    }

    /// The mistakes on the screen, as strips under the words.
    pub(super) fn mistakes(&mut self, height: f32, window: &mut Window, cx: &mut Context<Self>) -> Vec<Rect> {
        if !self.is_spelled(cx) {
            self.spelling = None;
            return Vec::new();
        }
        let speller = speller(cx);
        if self.spelling.is_none() {
            let (tell, hear) = async_channel::unbounded::<(u64, Vec<Range<usize>>)>();
            let task = cx.spawn(async move |this: gpui_kit::WeakEntity<Self>, cx| {
                while let Ok((key, found)) = hear.recv().await {
                    let going = this.update(cx, |this, cx| {
                        if let Some(spelling) = &mut this.spelling {
                            spelling.asked.remove(&key);
                            let some = !found.is_empty();
                            spelling.known.insert(key, Rc::new(found));
                            if some {
                                cx.notify();
                            }
                        }
                    });
                    if going.is_err() {
                        return;
                    }
                }
            });
            self.spelling = Some(Spelling { known: HashMap::new(), asked: HashSet::new(), tell, _hear: task });
        }
        let lines: Vec<usize> = self.frame.lines.iter().map(|l| l.number).collect();
        let mut wrong = Vec::new();
        for line in lines {
            let Some((start, text)) = self.prose_of(line).filter(|(_, text)| !text.trim().is_empty()) else { continue };
            let key = hash(&text);
            let Some(spelling) = &mut self.spelling else { break };
            match spelling.known.get(&key) {
                Some(found) => wrong.extend(found.iter().map(|r| start + r.start..start + r.end)),
                None if spelling.asked.insert(key) => {
                    let tell = spelling.tell.clone();
                    speller.check(text, move |found| {
                        let _ = tell.try_send((key, found));
                    });
                }
                None => {}
            }
            if spelling.known.len() > MOST_KNOWN {
                spelling.known.clear();
            }
        }
        // A word is not wrong while it is being written.
        let caret = self.selection.is_empty().then_some(self.selection.head);
        wrong.retain(|word| caret.is_none_or(|at| at < word.start || at > word.end));
        wrong.iter().flat_map(|word| self.strips(word, false, height, window, cx)).collect()
    }

    /// The mistake the caret stands in.
    pub fn mistake_here(&self) -> Option<(Range<usize>, String)> {
        let at = self.selection.head;
        let (start, text) = self.prose_of(self.rope().line_of(at))?;
        let found = self.spelling.as_ref()?.known.get(&hash(&text))?;
        let word = found.iter().find(|w| (start + w.start..=start + w.end).contains(&at))?;
        Some((start + word.start..start + word.end, text[word.clone()].to_string()))
    }

    pub fn put_word(&mut self, range: Range<usize>, word: &str, cx: &mut Context<Self>) {
        let end = range.start + word.len();
        let after = Selection { anchor: end, head: end };
        self.replace(range, word, after, Doing::Other, cx);
    }

    /// The word is right from now on: in the dictionary of Windows, or only until the program ends.
    pub fn accept_word(&mut self, word: String, for_good: bool, cx: &mut Context<Self>) {
        let speller = speller(cx);
        if for_good {
            speller.learn(word)
        } else {
            speller.skip(word)
        }
        self.spelling = None;
        cx.notify();
    }
}

/// What the speller would write instead. A menu waits for it, so it does not wait long.
pub fn suggestions(word: &str, cx: &mut App) -> Vec<String> {
    let (tell, hear) = std::sync::mpsc::channel();
    speller(cx).suggest(word.to_string(), move |words| {
        let _ = tell.send(words);
    });
    let mut words = hear.recv_timeout(Duration::from_millis(250)).unwrap_or_default();
    words.truncate(6);
    words
}

fn hash(text: &str) -> u64 {
    let mut hasher = DefaultHasher::new();
    text.hash(&mut hasher);
    hasher.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_words_to_be_read_are_checked() {
        let text = "- **Слово** и `код`, [ссылка](https://a.b/ошыбка) https://c.d\n";
        let rope = Rope::from_str(text);
        let doc = markdown::parse(text);
        let line = rope.line_text(0);
        let prose = prose(&line, 0, &doc.line(0), doc.inlines(0));
        assert_eq!(prose.len(), line.len());
        assert_eq!(prose.split_whitespace().collect::<Vec<_>>(), ["Слово", "и", ",", "ссылка"]);
        assert_eq!(prose.find("ссылка"), line.find("ссылка"));
    }
}
