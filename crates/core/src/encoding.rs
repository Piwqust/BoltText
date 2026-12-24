//! Which letters the bytes of a file are.
//!
//! A byte order mark says it outright; text that is valid UTF-8 is UTF-8; zeros in every other byte
//! give UTF-16 away. What is left is an old one-byte encoding, guessed from the letters as Firefox
//! does it. Bytes that are no text at all are told apart first.

use chardetng::{EncodingDetector, Iso2022JpDetection, Utf8Detection};
use encoding_rs::{CoderResult, EncoderResult, Encoding, UTF_8};

/// How the letters of a file are written down.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Charset {
    kind: Kind,
    /// The file begins with a byte order mark.
    pub bom: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    Known(&'static Encoding),
    Utf16 { big: bool },
    Utf32 { big: bool },
}

/// The encodings offered in the list, the common ones first.
const OFFERED: &[&str] = &[
    "UTF-8",
    "UTF-16LE",
    "UTF-16BE",
    "windows-1251",
    "KOI8-R",
    "IBM866",
    "ISO-8859-5",
    "x-mac-cyrillic",
    "windows-1252",
    "windows-1250",
    "ISO-8859-2",
    "windows-1253",
    "windows-1254",
    "windows-1255",
    "windows-1256",
    "windows-1257",
    "windows-1258",
    "KOI8-U",
    "GBK",
    "gb18030",
    "Big5",
    "Shift_JIS",
    "EUC-JP",
    "EUC-KR",
    "UTF-32LE",
    "UTF-32BE",
];

impl Charset {
    pub const UTF8: Self = Self { kind: Kind::Known(UTF_8), bom: false };

    pub fn by_name(name: &str) -> Option<Self> {
        let kind = match name.to_ascii_uppercase().as_str() {
            "UTF-16LE" | "UTF-16" => Kind::Utf16 { big: false },
            "UTF-16BE" => Kind::Utf16 { big: true },
            "UTF-32LE" | "UTF-32" => Kind::Utf32 { big: false },
            "UTF-32BE" => Kind::Utf32 { big: true },
            _ => Kind::Known(Encoding::for_label(name.as_bytes())?),
        };
        Some(Self { kind, bom: !matches!(kind, Kind::Known(_)) })
    }

    pub fn offered() -> impl Iterator<Item = Self> {
        OFFERED.iter().filter_map(|name| Self::by_name(name))
    }

    /// The name people know it by.
    pub fn name(&self) -> &'static str {
        match self.kind {
            Kind::Known(e) => match e.name() {
                "windows-1251" => "Windows-1251",
                "windows-1252" => "Windows-1252",
                "windows-1250" => "Windows-1250",
                "windows-1253" => "Windows-1253",
                "windows-1254" => "Windows-1254",
                "windows-1255" => "Windows-1255",
                "windows-1256" => "Windows-1256",
                "windows-1257" => "Windows-1257",
                "windows-1258" => "Windows-1258",
                "IBM866" => "DOS 866",
                "x-mac-cyrillic" => "Mac Cyrillic",
                "gb18030" => "GB18030",
                other => other,
            },
            Kind::Utf16 { big: false } => "UTF-16 LE",
            Kind::Utf16 { big: true } => "UTF-16 BE",
            Kind::Utf32 { big: false } => "UTF-32 LE",
            Kind::Utf32 { big: true } => "UTF-32 BE",
        }
    }

    pub fn is_utf8(&self) -> bool {
        self.kind == Kind::Known(UTF_8)
    }

    /// The same encoding as a file that begins with these bytes has it.
    pub fn as_in(self, bytes: &[u8]) -> Self {
        let marked = Self { bom: true, ..self };
        let mark = marked.mark();
        Self { bom: !mark.is_empty() && bytes.starts_with(mark), ..self }
    }

    fn mark(&self) -> &'static [u8] {
        match self.kind {
            _ if !self.bom => &[],
            Kind::Known(e) if e == UTF_8 => &[0xEF, 0xBB, 0xBF],
            Kind::Known(_) => &[],
            Kind::Utf16 { big: false } => &[0xFF, 0xFE],
            Kind::Utf16 { big: true } => &[0xFE, 0xFF],
            Kind::Utf32 { big: false } => &[0xFF, 0xFE, 0, 0],
            Kind::Utf32 { big: true } => &[0, 0, 0xFE, 0xFF],
        }
    }

    /// Finds out how `bytes` are written. `None`: this is no text. `home` is the country of the
    /// person's system as a domain ("ru"): it settles short texts that could be several things.
    pub fn detect(bytes: &[u8], home: Option<&str>) -> Option<Self> {
        let marked = |kind| Some(Self { kind, bom: true });
        match bytes {
            [0xEF, 0xBB, 0xBF, ..] => return marked(Kind::Known(UTF_8)),
            [0xFF, 0xFE, 0, 0, ..] if bytes.len().is_multiple_of(4) => return marked(Kind::Utf32 { big: false }),
            [0, 0, 0xFE, 0xFF, ..] => return marked(Kind::Utf32 { big: true }),
            [0xFF, 0xFE, ..] => return marked(Kind::Utf16 { big: false }),
            [0xFE, 0xFF, ..] => return marked(Kind::Utf16 { big: true }),
            _ => {}
        }
        if let Some(big) = looks_like_utf16(bytes) {
            return Some(Self { kind: Kind::Utf16 { big }, bom: false });
        }
        let sample = &bytes[..bytes.len().min(64 * 1024)];
        if is_binary(sample) {
            return None;
        }
        if std::str::from_utf8(bytes).is_ok() {
            return Some(Self::UTF8);
        }
        let mut detector = EncodingDetector::new(Iso2022JpDetection::Allow);
        detector.feed(&bytes[..bytes.len().min(1 << 20)], bytes.len() <= 1 << 20);
        let home = home.filter(|h| h.bytes().all(|b| b.is_ascii_lowercase()));
        let guess = detector.guess(home.map(str::as_bytes), Utf8Detection::Deny);
        // Almost everything is UTF-8 with a few broken bytes, a log cut in the middle for one.
        let broken = broken_utf8(sample);
        let kind = if broken.0 > 0 && broken.0 * 50 < broken.1 { UTF_8 } else { guess };
        Some(Self { kind: Kind::Known(kind), bom: false })
    }

    /// Whether the first bytes of a file look like text. Cheap enough for a list of files.
    pub fn is_text(head: &[u8]) -> bool {
        matches!(head, [0xFF, 0xFE, ..] | [0xFE, 0xFF, ..] | [0xEF, 0xBB, 0xBF, ..])
            || looks_like_utf16(head).is_some()
            || !is_binary(head)
    }

    /// The text, and whether some bytes meant nothing and became "�".
    pub fn decode(&self, bytes: Vec<u8>) -> (String, bool) {
        let mark = self.mark();
        let skip = if !mark.is_empty() && bytes.starts_with(mark) { mark.len() } else { 0 };
        match self.kind {
            Kind::Known(e) if e == UTF_8 && skip == 0 => match String::from_utf8(bytes) {
                Ok(text) => (text, false),
                Err(broken) => (String::from_utf8_lossy(broken.as_bytes()).into_owned(), true),
            },
            Kind::Known(e) => {
                let (text, broken) = e.decode_without_bom_handling(&bytes[skip..]);
                (text.into_owned(), broken)
            }
            Kind::Utf16 { big } => {
                let e = if big { encoding_rs::UTF_16BE } else { encoding_rs::UTF_16LE };
                let (text, broken) = e.decode_without_bom_handling(&bytes[skip..]);
                (text.into_owned(), broken)
            }
            Kind::Utf32 { big } => {
                let mut broken = !(bytes.len() - skip).is_multiple_of(4);
                let letters = bytes[skip..].as_chunks::<4>().0.iter().map(|b| {
                    let code = if big { u32::from_be_bytes(*b) } else { u32::from_le_bytes(*b) };
                    char::from_u32(code).unwrap_or_else(|| {
                        broken = true;
                        char::REPLACEMENT_CHARACTER
                    })
                });
                let text = letters.collect();
                (text, broken)
            }
        }
    }
}

/// Turns pieces of text into the bytes of a file.
pub struct Writer {
    charset: Charset,
    encoder: Option<encoding_rs::Encoder>,
    /// A letter this encoding has no place for.
    pub missing: Option<char>,
}

impl Writer {
    pub fn new(charset: Charset, out: &mut Vec<u8>) -> Self {
        out.extend_from_slice(charset.mark());
        let encoder = match charset.kind {
            Kind::Known(e) if e != UTF_8 => Some(e.new_encoder()),
            _ => None,
        };
        Self { charset, encoder, missing: None }
    }

    pub fn push(&mut self, mut text: &str, out: &mut Vec<u8>) {
        match self.charset.kind {
            Kind::Utf16 { big } => text.encode_utf16().for_each(|unit| {
                out.extend_from_slice(&if big { unit.to_be_bytes() } else { unit.to_le_bytes() });
            }),
            Kind::Utf32 { big } => text.chars().for_each(|c| {
                let code = c as u32;
                out.extend_from_slice(&if big { code.to_be_bytes() } else { code.to_le_bytes() });
            }),
            Kind::Known(_) => {
                let Some(encoder) = &mut self.encoder else {
                    return out.extend_from_slice(text.as_bytes());
                };
                loop {
                    let room =
                        encoder.max_buffer_length_from_utf8_without_replacement(text.len()).unwrap_or(text.len() * 4);
                    out.reserve(room.max(16));
                    let (result, read) = encoder.encode_from_utf8_to_vec_without_replacement(text, out, false);
                    text = &text[read..];
                    match result {
                        EncoderResult::InputEmpty => break,
                        EncoderResult::OutputFull => {}
                        EncoderResult::Unmappable(letter) => {
                            self.missing.get_or_insert(letter);
                            out.push(b'?');
                        }
                    }
                }
            }
        }
    }

    pub fn finish(mut self, out: &mut Vec<u8>) -> Option<char> {
        if let Some(encoder) = &mut self.encoder {
            out.reserve(16);
            let (result, ..) = encoder.encode_from_utf8_to_vec("", out, true);
            debug_assert!(matches!(result, CoderResult::InputEmpty));
        }
        self.missing
    }
}

/// UTF-16 without a mark: spaces, digits and line breaks leave a zero in every other byte.
fn looks_like_utf16(bytes: &[u8]) -> Option<bool> {
    let head = &bytes[..bytes.len().min(8192) & !1];
    if head.len() < 4 {
        return None;
    }
    let zeros = |odd: usize| head.iter().skip(odd).step_by(2).filter(|b| **b == 0).count();
    let (even, odd) = (zeros(0), zeros(1));
    let pairs = head.len() / 2;
    let big = match (even, odd) {
        (0, n) if n * 12 > pairs => false,
        (n, 0) if n * 12 > pairs => true,
        _ => return None,
    };
    let units =
        head.as_chunks::<2>().0.iter().map(|b| if big { u16::from_be_bytes(*b) } else { u16::from_le_bytes(*b) });
    let good =
        char::decode_utf16(units).filter(|c| c.as_ref().is_ok_and(|c| !c.is_control() || c.is_whitespace())).count();
    (good * 100 > pairs * 95).then_some(big)
}

fn is_binary(sample: &[u8]) -> bool {
    if sample.is_empty() {
        return false;
    }
    let zeros = memchr::memchr_iter(0, sample).count();
    if zeros > 0 {
        // A log may be padded with a zero here and there; a program or a picture is full of them.
        let text = std::str::from_utf8(sample).is_ok() || broken_utf8(sample).0 == 0;
        return !text || zeros * 500 > sample.len();
    }
    let odd = sample.iter().filter(|b| matches!(b, 1..=8 | 14..=26 | 28..=31 | 127)).count();
    odd * 20 > sample.len()
}

/// How many places are no UTF-8, and how many letters outside ASCII are. The cut at the end of a
/// sample does not count.
fn broken_utf8(sample: &[u8]) -> (usize, usize) {
    let (mut broken, mut letters) = (0, 0);
    for chunk in sample.utf8_chunks() {
        letters += chunk.valid().bytes().filter(|b| *b >= 0xC0).count();
        broken += !chunk.invalid().is_empty() as usize;
    }
    if sample.utf8_chunks().last().is_some_and(|c| (1..4).contains(&c.invalid().len())) {
        broken = broken.saturating_sub(1);
    }
    (broken, letters)
}

/// What stands at the end of a line.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LineEnding {
    Lf,
    CrLf,
    Cr,
    /// Several kinds in one file. They stay in the text as they are, so that saving changes none.
    Mixed,
}

impl LineEnding {
    pub fn name(self) -> &'static str {
        match self {
            Self::Lf => "LF",
            Self::CrLf => "CRLF",
            Self::Cr => "CR",
            Self::Mixed => "Mixed",
        }
    }

    pub fn by_name(name: &str) -> Option<Self> {
        [Self::Lf, Self::CrLf, Self::Cr, Self::Mixed].into_iter().find(|e| e.name() == name)
    }

    pub fn native() -> Self {
        if cfg!(windows) { Self::CrLf } else { Self::Lf }
    }

    /// The text with "\n" at the end of its lines, and what stood there.
    pub fn take(text: String) -> (String, Option<Self>) {
        let bytes = text.as_bytes();
        let (mut lf, mut crlf, mut cr) = (0usize, 0usize, 0usize);
        for at in memchr::memchr2_iter(b'\r', b'\n', bytes) {
            match bytes[at] {
                b'\r' if bytes.get(at + 1) == Some(&b'\n') => crlf += 1,
                b'\r' => cr += 1,
                _ if at > 0 && bytes[at - 1] == b'\r' => {}
                _ => lf += 1,
            }
        }
        match (lf, crlf, cr) {
            (0, 0, 0) => (text, None),
            (_, 0, 0) => (text, Some(Self::Lf)),
            (0, _, 0) => (without_cr(text), Some(Self::CrLf)),
            (0, 0, _) => (text.replace('\r', "\n"), Some(Self::Cr)),
            _ => (text, Some(Self::Mixed)),
        }
    }

    /// Writes a piece of the text with its line ends as they are in the file.
    pub fn put(self, text: &str, mut write: impl FnMut(&str)) {
        let end = match self {
            Self::Lf | Self::Mixed => return write(text),
            Self::CrLf => "\r\n",
            Self::Cr => "\r",
        };
        let mut from = 0;
        for at in memchr::memchr_iter(b'\n', text.as_bytes()) {
            write(&text[from..at]);
            write(end);
            from = at + 1;
        }
        write(&text[from..]);
    }
}

fn without_cr(text: String) -> String {
    let mut bytes = text.into_bytes();
    let (mut to, mut from) = (0, 0);
    while let Some(at) = memchr::memchr(b'\r', &bytes[from..]) {
        bytes.copy_within(from..from + at, to);
        to += at;
        from += at + 1;
    }
    let end = bytes.len();
    bytes.copy_within(from..end, to);
    bytes.truncate(to + end - from);
    // Only whole ASCII letters went away.
    String::from_utf8(bytes).expect("text without its CRs is still text")
}

#[cfg(test)]
mod tests {
    use super::*;

    const PANGRAM: &str = "Съешь же ещё этих мягких французских булок, да выпей чаю.\r\nВторая строка — с тире.\r\n";

    fn bytes_of(name: &str, text: &str) -> Vec<u8> {
        let mut out = Vec::new();
        let mut writer = Writer::new(Charset { bom: false, ..Charset::by_name(name).unwrap() }, &mut out);
        writer.push(text, &mut out);
        writer.finish(&mut out);
        out
    }

    #[test]
    fn russian_text_is_read_in_every_old_encoding() {
        let text = PANGRAM.replace('—', "-");
        for (name, shown) in [
            ("windows-1251", "Windows-1251"),
            ("KOI8-R", "KOI8-U"),
            ("IBM866", "DOS 866"),
            ("UTF-16LE", "UTF-16 LE"),
            ("UTF-8", "UTF-8"),
        ] {
            let bytes = bytes_of(name, &text);
            let found = Charset::detect(&bytes, Some("ru")).unwrap();
            assert_eq!(found.name(), shown, "{name}");
            assert_eq!(found.decode(bytes).0, text, "{name}");
        }
    }

    #[test]
    fn a_mark_at_the_start_comes_back() {
        for name in ["UTF-16LE", "UTF-16BE", "UTF-32LE", "UTF-32BE"] {
            let charset = Charset::by_name(name).unwrap();
            let mut bytes = Vec::new();
            let mut writer = Writer::new(charset, &mut bytes);
            writer.push(PANGRAM, &mut bytes);
            writer.finish(&mut bytes);
            let found = Charset::detect(&bytes, None).unwrap();
            assert_eq!(found, charset);
            assert_eq!(found.decode(bytes).0, PANGRAM);
        }
    }

    #[test]
    fn programs_and_pictures_are_no_text() {
        let png = [
            0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 0x0D, b'I', b'H', b'D', b'R', 0, 0, 1, 0, 0, 0, 1,
            0,
        ];
        assert_eq!(Charset::detect(&png, None), None);
        let noise: Vec<u8> = (0..4096u32).map(|i| (i.wrapping_mul(2654435761) >> 24) as u8).collect();
        assert_eq!(Charset::detect(&noise, None), None);
    }

    #[test]
    fn an_empty_file_is_text() {
        assert_eq!(Charset::detect(&[], None), Some(Charset::UTF8));
    }

    #[test]
    fn a_letter_without_a_place_is_named() {
        let mut out = Vec::new();
        let mut writer = Writer::new(Charset::by_name("windows-1251").unwrap(), &mut out);
        writer.push("цена 5 ₽ и 日", &mut out);
        assert_eq!(writer.finish(&mut out), Some('₽'));
    }

    #[test]
    fn line_ends_go_and_come_back() {
        for (text, ending) in [
            ("a\r\nb\r\n", LineEnding::CrLf),
            ("a\nb", LineEnding::Lf),
            ("a\rb\r", LineEnding::Cr),
            ("a\r\nb\nc", LineEnding::Mixed),
        ] {
            let (plain, found) = LineEnding::take(text.to_string());
            assert_eq!(found, Some(ending));
            let mut back = String::new();
            ending.put(&plain, |piece| back.push_str(piece));
            assert_eq!(back, text);
        }
    }
}
