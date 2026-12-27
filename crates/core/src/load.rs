//! A large text is read, checked and put into its rope by all processors together, each with a part of its own.
//!
//! Only what is plain goes this way: every byte is a letter, and what stands at the ends of the lines is known from the
//! beginning. Whatever is not like that is left to [`crate::file::open`], which looks at the whole file at leisure.

use std::{
    fs::File,
    io,
    num::NonZero,
    ops::Range,
    sync::atomic::{AtomicBool, AtomicUsize, Ordering},
    thread,
};

use ropey::{Piece, Rope};

use crate::encoding::{Charset, LineEnding, Unit};

/// A smaller file is there sooner than the threads are.
pub const LARGE: usize = 4 << 20;
/// What one thread takes at a time. It fits into the memory a processor has for itself.
const PART: usize = 1 << 20;
/// More threads than this only wait for the memory: with sixteen it takes longer again.
const MOST_THREADS: usize = 8;
/// How far behind the end of a part one has to look to see where it really ends.
const MORE: usize = 8;

/// Where the bytes are.
#[derive(Clone, Copy)]
pub enum Source<'a> {
    File(&'a File),
    Memory(&'a [u8]),
}

impl Source<'_> {
    /// Fills `out` from the place `at`. False: there is less than that, somebody has cut the file meanwhile.
    fn read(self, at: usize, out: &mut [u8]) -> io::Result<bool> {
        match self {
            Self::Memory(bytes) => {
                let Some(part) = bytes.get(at..at + out.len()) else { return Ok(false) };
                out.copy_from_slice(part);
                Ok(true)
            }
            Self::File(file) => read_at(file, at as u64, out).map(|read| read == out.len()),
        }
    }
}

/// Reads at a place without moving the place others read from. How much there was.
pub fn read_at(file: &File, at: u64, out: &mut [u8]) -> io::Result<usize> {
    let mut done = 0;
    while done < out.len() {
        #[cfg(windows)]
        let read = std::os::windows::fs::FileExt::seek_read(file, &mut out[done..], at + done as u64);
        #[cfg(unix)]
        let read = std::os::unix::fs::FileExt::read_at(file, &mut out[done..], at + done as u64);
        match read {
            Ok(0) => break,
            Ok(read) => done += read,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error) => return Err(error),
        }
    }
    Ok(done)
}

/// The text of `len` bytes, and what stands at the ends of its lines. None: it is not as plain as that.
pub fn load(source: Source<'_>, len: usize, charset: Charset) -> io::Result<Option<(Rope, Option<LineEnding>)>> {
    let Some(unit) = charset.unit() else { return Ok(None) };
    let start = charset.mark().len();
    let job = Job { source, len, start, unit, charset };
    // The first part tells what the others have to look like.
    let mut first = Hand::default();
    let Some(text) = job.text(0, &mut first)? else { return Ok(None) };
    let ends = Ends::of(text);
    let ending = match ends {
        Ends { cr: 0, crlf: 0, .. } => LineEnding::Lf,
        Ends { cr: 0, lf: 0, .. } => LineEnding::CrLf,
        Ends { lf: 0, crlf: 0, .. } => return Ok(None),
        _ => LineEnding::Mixed,
    };
    let rope = match job.run(ending)? {
        Done::Rope(rope) => rope,
        Done::Odd => return Ok(None),
        // Nothing was known before this.
        Done::OtherEnds if ends.none() => return Ok(None),
        // One kind in the first part, another further down.
        Done::OtherEnds => match job.run(LineEnding::Mixed)? {
            Done::Rope(rope) => return Ok(Some((rope, Some(LineEnding::Mixed)))),
            _ => return Ok(None),
        },
    };
    let has_lines = !ends.none() || rope.len_lines(ropey::LineType::LF) > 1;
    Ok(Some((rope, has_lines.then_some(ending))))
}

/// The same as `Rope::from_str`, sooner.
pub fn rope_of(text: &str) -> Rope {
    if text.len() < LARGE {
        return Rope::from_str(text);
    }
    let part = |number: usize| {
        let place = |at: usize| text.ceil_char_boundary((at * PART).min(text.len()));
        let mut piece = Piece::new();
        piece.append(&text[place(number)..place(number + 1)]);
        Some(piece.finish())
    };
    Rope::from_pieces(in_parts(text.len().div_ceil(PART), |number, _: &mut ()| part(number)).unwrap_or_default())
}

/// Calls `work` with every number below `count` on several threads. What came out stands in the order of the numbers. None
/// as soon as one of the calls gives none. Every thread has something of its own that it may use again and again.
fn in_parts<H: Default, T: Send>(count: usize, work: impl Fn(usize, &mut H) -> Option<T> + Sync) -> Option<Vec<T>> {
    let threads = thread::available_parallelism().map_or(1, NonZero::get).min(MOST_THREADS).min(count.max(1));
    let (next, over) = (AtomicUsize::new(0), AtomicBool::new(false));
    let hand = || {
        let (mut own, mut done) = (H::default(), Vec::new());
        while !over.load(Ordering::Relaxed) {
            let number = next.fetch_add(1, Ordering::Relaxed);
            if number >= count {
                break;
            }
            match work(number, &mut own) {
                Some(one) => done.push((number, one)),
                None => over.store(true, Ordering::Relaxed),
            }
        }
        done
    };
    let mut all: Vec<(usize, T)> = thread::scope(|scope| {
        let others: Vec<_> =
            (1..threads).filter_map(|_| thread::Builder::new().spawn_scoped(scope, hand).ok()).collect();
        let mut all = hand();
        for other in others {
            all.extend(other.join().unwrap_or_else(|panic| std::panic::resume_unwind(panic)));
        }
        all
    });
    if over.into_inner() {
        return None;
    }
    all.sort_unstable_by_key(|(number, _)| *number);
    Some(all.into_iter().map(|(_, one)| one).collect())
}

/// What a thread uses again for every part.
#[derive(Default)]
struct Hand {
    bytes: Vec<u8>,
    text: String,
    without_cr: String,
}

struct Job<'a> {
    source: Source<'a>,
    len: usize,
    /// Behind the byte order mark.
    start: usize,
    unit: Unit,
    charset: Charset,
}

enum Done {
    Rope(Rope),
    /// Something in it is no letter.
    Odd,
    /// The lines do not all end as was said.
    OtherEnds,
}

impl Job<'_> {
    fn count(&self) -> usize {
        self.len.saturating_sub(self.start).div_ceil(PART).max(1)
    }

    fn run(&self, ending: LineEnding) -> io::Result<Done> {
        let (failed, other) = (std::sync::Mutex::new(None), AtomicBool::new(false));
        let work = |number: usize, hand: &mut Hand| -> Option<Piece> {
            let mut out = std::mem::take(&mut hand.without_cr);
            let text = match self.text(number, hand) {
                Ok(text) => text?,
                Err(error) => {
                    *failed.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Some(error);
                    return None;
                }
            };
            let mut piece = Piece::new();
            let good = match ending {
                LineEnding::Lf => memchr::memchr(b'\r', text.as_bytes()).is_none().then(|| piece.append(text)),
                LineEnding::CrLf => without_cr(text, &mut out).then(|| piece.append(&out)),
                _ => {
                    piece.append(text);
                    Some(())
                }
            };
            hand.without_cr = out;
            if good.is_none() {
                other.store(true, Ordering::Relaxed);
                return None;
            }
            Some(piece.finish())
        };
        let pieces = in_parts(self.count(), work);
        if let Some(error) = failed.into_inner().unwrap_or_else(std::sync::PoisonError::into_inner) {
            return Err(error);
        }
        Ok(match pieces {
            Some(pieces) => Done::Rope(Rope::from_pieces(pieces)),
            None if other.into_inner() => Done::OtherEnds,
            None => Done::Odd,
        })
    }

    /// The letters of a part. It begins and ends between two of them, and never within the end of a line.
    fn text<'h>(&self, number: usize, hand: &'h mut Hand) -> io::Result<Option<&'h str>> {
        let from = (self.start + number * PART).min(self.len);
        let to = (from + PART).min(self.len);
        let read = from..(to + MORE).min(self.len);
        hand.bytes.resize(read.len(), 0);
        if !self.source.read(read.start, &mut hand.bytes)? {
            return Ok(None);
        }
        // The part before this one looks at the same bytes and comes to the same place.
        let begin = if number == 0 { 0 } else { self.edge(&hand.bytes, 0) };
        let end = if to == self.len { hand.bytes.len() } else { self.edge(&hand.bytes, to - from) };
        let part: Range<usize> = begin.min(end)..end;
        Ok(self.charset.decode_plain(&hand.bytes[part], &mut hand.text))
    }

    /// The first place from `at` on that lies between two letters, and not before the LF of a CR.
    fn edge(&self, bytes: &[u8], mut at: usize) -> usize {
        let rest = |at: usize| bytes.get(at..).unwrap_or_default();
        match self.unit {
            Unit::Byte => at += (rest(at).first() == Some(&b'\n')) as usize,
            Unit::Utf8 => {
                at += rest(at).iter().take(3).take_while(|b| matches!(b, 0x80..=0xBF)).count();
                at += (rest(at).first() == Some(&b'\n')) as usize;
            }
            Unit::Pair { big } => {
                let unit = |at: usize| {
                    let pair = rest(at).first_chunk::<2>()?;
                    Some(if big { u16::from_be_bytes(*pair) } else { u16::from_le_bytes(*pair) })
                };
                at += 2 * matches!(unit(at), Some(0xDC00..=0xDFFF)) as usize;
                at += 2 * (unit(at) == Some(b'\n' as u16)) as usize;
            }
        }
        at.min(bytes.len())
    }
}

/// How many lines end in each way.
#[derive(Clone, Copy)]
struct Ends {
    lf: usize,
    crlf: usize,
    cr: usize,
}

impl Ends {
    fn of(text: &str) -> Self {
        let (lf, crlf, cr) = LineEnding::count(text);
        Self { lf, crlf, cr }
    }

    fn none(self) -> bool {
        self.lf + self.crlf + self.cr == 0
    }
}

/// Puts the text into `out` without the CR before every LF. False: one of them stands alone.
fn without_cr(text: &str, out: &mut String) -> bool {
    out.clear();
    out.reserve(text.len());
    let bytes = text.as_bytes();
    let (mut from, mut ends) = (0, 0);
    for at in memchr::memchr_iter(b'\r', bytes) {
        if bytes.get(at + 1) != Some(&b'\n') {
            return false;
        }
        out.push_str(&text[from..at]);
        from = at + 1;
        ends += 1;
    }
    out.push_str(&text[from..]);
    memchr::memchr_iter(b'\n', bytes).count() == ends
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{chance::chance, encoding::Writer};

    fn bytes_of(charset: Charset, text: &str) -> Vec<u8> {
        let mut out = Vec::new();
        let mut writer = Writer::new(charset, &mut out);
        writer.push(text, &mut out);
        assert_eq!(writer.finish(&mut out), None);
        out
    }

    /// What the plain way makes of the same bytes.
    fn slowly(charset: Charset, bytes: &[u8]) -> (String, Option<LineEnding>) {
        let mut charset = charset;
        LineEnding::take(charset.decode(bytes.to_vec()).0)
    }

    fn check(charset: Charset, bytes: &[u8]) -> Option<LineEnding> {
        let (rope, ending) =
            load(Source::Memory(bytes), bytes.len(), charset).unwrap().unwrap_or_else(|| panic!("{}", charset.name()));
        rope.assert_invariants();
        let (text, slow) = slowly(charset, bytes);
        assert!(rope == text.as_str(), "{}", charset.name());
        assert_eq!(ending, slow, "{}", charset.name());
        ending
    }

    #[test]
    fn parts_make_the_same_text_as_the_whole() {
        // Lines of every length: the edges of the parts fall on every place of a letter and of a line end.
        for end in ["\n", "\r\n"] {
            for (name, line) in [
                ("UTF-8", "Привет, мир — 日本 😀 and so on"),
                ("windows-1251", "Привет, мир — и так далее"),
                ("UTF-16LE", "Привет, мир — 日本 😀😀😀"),
                ("UTF-16BE", "😀😀😀 Привет"),
            ] {
                for extra in 0..7 {
                    let charset = Charset::by_name(name).unwrap();
                    let text = format!("{}{line}{end}", "x".repeat(extra)).repeat(3 * PART / (line.len() * 2) + 1);
                    let ending = check(charset, &bytes_of(charset, &text));
                    assert_eq!(ending, Some(if end == "\n" { LineEnding::Lf } else { LineEnding::CrLf }));
                }
            }
        }
    }

    #[test]
    fn a_line_end_on_the_edge_of_a_part_stays_whole() {
        for place in [PART - 2, PART - 1, PART, PART + 1] {
            let mut text = "a\r\n".to_string() + &"b".repeat(3 * PART);
            text.replace_range(place..place + 2, "\r\n");
            assert_eq!(check(Charset::UTF8, text.as_bytes()), Some(LineEnding::CrLf), "{place}");
        }
    }

    #[test]
    fn line_ends_of_several_kinds_stay() {
        let mut text = "one\n".repeat(PART);
        text.push_str("two\r\n");
        assert_eq!(check(Charset::UTF8, text.as_bytes()), Some(LineEnding::Mixed));
        let mut text = "one\r\n".repeat(PART);
        text.push_str("two\n");
        assert_eq!(check(Charset::UTF8, text.as_bytes()), Some(LineEnding::Mixed));
        assert_eq!(check(Charset::UTF8, "a".repeat(3 * PART).as_bytes()), None);
    }

    #[test]
    fn what_is_not_plain_is_left_to_others() {
        let load = |bytes: &[u8]| load(Source::Memory(bytes), bytes.len(), Charset::UTF8).unwrap();
        let mut bytes = "text\n".repeat(PART).into_bytes();
        bytes[3 * PART + 7] = 0xFF;
        assert!(load(&bytes).is_none(), "a byte that is no letter");
        let mut text = "text\n".repeat(PART);
        text.insert(2 * PART, '\u{10FF41}');
        assert!(load(text.as_bytes()).is_none(), "a sign that stands for a byte");
        assert!(load("text\r".repeat(PART).as_bytes()).is_none(), "an old Mac");
        let mut text = "a".repeat(2 * PART);
        text.push_str("\r\n");
        assert!(load(text.as_bytes()).is_none(), "the first line end comes late");
    }

    #[test]
    fn a_file_that_became_shorter_is_read_anew() {
        let text = "text\n".repeat(PART);
        assert!(load(Source::Memory(text.as_bytes()), text.len() + 1, Charset::UTF8).unwrap().is_none());
    }

    #[test]
    fn a_rope_of_parts_can_be_edited() {
        let mut text = "Hello — привет, 日本 😀\n".repeat(LARGE / 30);
        let mut rope = rope_of(&text);
        rope.assert_invariants();
        assert!(rope == text.as_str());
        let mut chance = chance(5);
        for _ in 0..60 {
            let from = text.floor_char_boundary(chance(text.len()));
            let to = text.ceil_char_boundary((from + chance(9000)).min(text.len()));
            rope.remove(from..to);
            rope.insert(from, "новое\n");
            text.replace_range(from..to, "новое\n");
        }
        rope.assert_invariants();
        assert!(rope == text.as_str());
    }
}
