//! Which letters the bytes of a file are.
//!
//! A byte order mark says it outright; text that is valid UTF-8 is UTF-8; zeros in every other byte
//! give UTF-16 away. What is left is an old one-byte encoding, guessed from the letters as Firefox
//! does it. Bytes that are no text at all are told apart first.
//!
//! A file may have bytes in the middle of its text that are no letters. They are kept: signs that no alphabet has stand
//! for them in the text, and when the file is saved they go back as they came.

use chardetng::{EncodingDetector, Iso2022JpDetection, Utf8Detection};
use encoding_rs::{CoderResult, DecoderResult, EncoderResult, Encoding, UTF_8};

/// The signs that stand for what is no letter are U+10F000 to U+10FFFF, all of which begin with these bytes in UTF-8.
/// A file that has such signs itself has its bytes kept the same way, so there is never a doubt.
const KEPT: [u8; 2] = [0xF4, 0x8F];
/// Stands for the first half of a pair of UTF-16 that has no other half; the next ones follow.
const HALF: u32 = 0x10F000;
const LAST_HALF: u32 = 0x10F7FF;
/// Stands for a byte 0; the other bytes follow.
const BYTE: u32 = 0x10FF00;

/// How the letters of a file are written down.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Charset {
    kind: Kind,
    /// The file begins with a byte order mark.
    pub bom: bool,
    /// Something in the file is no letter: signs stand for it in the text and go back as bytes. Whoever keeps the text
    /// apart from its file keeps this with it, or the signs are letters like any other.
    pub kept: bool,
}

/// What a letter is made of.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Unit {
    /// Every byte is one.
    Byte,
    Utf8,
    /// UTF-16.
    Pair {
        big: bool,
    },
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
    pub const UTF8: Self = Self { kind: Kind::Known(UTF_8), bom: false, kept: false };

    pub fn by_name(name: &str) -> Option<Self> {
        let kind = match name.to_ascii_uppercase().as_str() {
            "UTF-16LE" | "UTF-16" => Kind::Utf16 { big: false },
            "UTF-16BE" => Kind::Utf16 { big: true },
            "UTF-32LE" | "UTF-32" => Kind::Utf32 { big: false },
            "UTF-32BE" => Kind::Utf32 { big: true },
            _ => Kind::Known(Encoding::for_label(name.as_bytes())?),
        };
        Some(Self { kind, bom: !matches!(kind, Kind::Known(_)), kept: false })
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

    /// How a text in this encoding can be cut without tearing a letter apart. None: that cannot be told without reading it
    /// from its beginning.
    pub(crate) fn unit(&self) -> Option<Unit> {
        match self.kind {
            Kind::Known(e) if e == UTF_8 => Some(Unit::Utf8),
            Kind::Known(e) => e.is_single_byte().then_some(Unit::Byte),
            Kind::Utf16 { big } => Some(Unit::Pair { big }),
            Kind::Utf32 { .. } => None,
        }
    }

    /// The text of these bytes, if every one of them is a letter and none looks like a sign that stands for a byte. `room`
    /// is used for it where the bytes are not the text already: it is there for the next ones too, and new memory costs more
    /// than the letters.
    pub(crate) fn decode_plain<'a>(&self, bytes: &'a [u8], room: &'a mut String) -> Option<&'a str> {
        let encoding = match self.kind {
            Kind::Known(e) if e == UTF_8 => {
                return std::str::from_utf8(bytes).ok().filter(|text| find_kept(text).is_none());
            }
            Kind::Known(e) => e,
            Kind::Utf16 { big: true } => encoding_rs::UTF_16BE,
            Kind::Utf16 { big: false } => encoding_rs::UTF_16LE,
            Kind::Utf32 { .. } => return None,
        };
        let mut decoder = encoding.new_decoder_without_bom_handling();
        room.clear();
        room.reserve(decoder.max_utf8_buffer_length_without_replacement(bytes.len())?);
        let (result, _) = decoder.decode_to_string_without_replacement(bytes, room, true);
        (result == DecoderResult::InputEmpty && find_kept(room).is_none()).then_some(room)
    }

    /// The text of the first bytes of a file, which may end in the middle of a letter. None: they are not plain.
    pub(crate) fn decode_beginning(&self, bytes: &[u8]) -> Option<String> {
        let mark = self.mark();
        let bytes = if bytes.starts_with(mark) { &bytes[mark.len()..] } else { bytes };
        let unit = self.unit()?;
        (0..4).find_map(|cut| {
            let whole = !matches!(unit, Unit::Pair { .. }) || (bytes.len() - cut.min(bytes.len())).is_multiple_of(2);
            let part = bytes.get(..bytes.len().checked_sub(cut)?)?;
            self.decode_plain(part, &mut String::new()).filter(|_| whole).map(String::from)
        })
    }

    pub(crate) fn mark(&self) -> &'static [u8] {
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
        let marked = |kind| Some(Self { kind, bom: true, kept: false });
        match bytes {
            [0xEF, 0xBB, 0xBF, ..] => return marked(Kind::Known(UTF_8)),
            [0xFF, 0xFE, 0, 0, ..] if bytes.len().is_multiple_of(4) => return marked(Kind::Utf32 { big: false }),
            [0, 0, 0xFE, 0xFF, ..] => return marked(Kind::Utf32 { big: true }),
            [0xFF, 0xFE, ..] => return marked(Kind::Utf16 { big: false }),
            [0xFE, 0xFF, ..] => return marked(Kind::Utf16 { big: true }),
            _ => {}
        }
        if let Some(big) = looks_like_utf16(bytes) {
            return Some(Self { kind: Kind::Utf16 { big }, bom: false, kept: false });
        }
        let sample = &bytes[..bytes.len().min(64 * 1024)];
        if is_binary(sample) {
            return None;
        }
        if std::str::from_utf8(bytes).is_ok() || mostly_utf8(bytes) {
            return Some(Self::UTF8);
        }
        let mut detector = EncodingDetector::new(Iso2022JpDetection::Allow);
        let enough = enough_letters(bytes);
        detector.feed(enough, enough.len() == bytes.len());
        let home = home.filter(|h| h.bytes().all(|b| b.is_ascii_lowercase()));
        let guess = detector.guess(home.map(str::as_bytes), Utf8Detection::Deny);
        Some(Self { kind: Kind::Known(guess), bom: false, kept: false })
    }

    /// The same from the first bytes of a large file, where they say enough: all of it is this, or the file is not plain.
    /// What was guessed from old letters has to be looked at as a whole.
    pub(crate) fn detect_plain(head: &[u8]) -> Option<Self> {
        if head.starts_with(&[0xFF, 0xFE, 0, 0]) {
            return None;
        }
        Self::detect(head, None).filter(|c| c.is_utf8() || matches!(c.kind, Kind::Utf16 { .. }))
    }

    /// Whether the first bytes of a file look like text. Cheap enough for a list of files.
    pub fn is_text(head: &[u8]) -> bool {
        matches!(head, [0xFF, 0xFE, ..] | [0xFE, 0xFF, ..] | [0xEF, 0xBB, 0xBF, ..])
            || looks_like_utf16(head).is_some()
            || !is_binary(head)
    }

    /// The text. What is no letter is in it too, as signs that go back to the same bytes. Also whether other bytes would
    /// come out all the same when it is written: some old encodings have two ways to write one letter.
    pub fn decode(&mut self, mut bytes: Vec<u8>) -> (String, bool) {
        let mark = self.mark();
        if !mark.is_empty() && bytes.starts_with(mark) {
            bytes.drain(..mark.len());
        }
        match self.kind {
            Kind::Known(e) if e == UTF_8 => (self.read_utf8(bytes), false),
            Kind::Known(e) => self.read_old(e, &bytes),
            Kind::Utf16 { big } => (self.read_utf16(&bytes, big), false),
            Kind::Utf32 { big } => {
                let (letters, rest) = bytes.as_chunks::<4>();
                let mut broken = !rest.is_empty();
                let letters = letters.iter().map(|b| {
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

    fn read_utf8(&mut self, bytes: Vec<u8>) -> String {
        let bytes = match String::from_utf8(bytes) {
            Ok(text) if find_kept(&text).is_none() => return text,
            Ok(text) => text.into_bytes(),
            Err(broken) => broken.into_bytes(),
        };
        self.kept = true;
        let own = memchr::memmem::find(&bytes, &KEPT).is_some();
        let mut out = String::with_capacity(bytes.len() + bytes.len() / 8);
        for chunk in bytes.utf8_chunks() {
            let mut valid = chunk.valid();
            while own && let Some(at) = find_kept(valid) {
                out.push_str(&valid[..at]);
                out.extend(valid.as_bytes()[at..at + 4].iter().map(|b| sign_of_byte(*b)));
                valid = &valid[at + 4..];
            }
            out.push_str(valid);
            out.extend(chunk.invalid().iter().map(|b| sign_of_byte(*b)));
        }
        out
    }

    fn read_utf16(&mut self, bytes: &[u8], big: bool) -> String {
        let encoding = if big { encoding_rs::UTF_16BE } else { encoding_rs::UTF_16LE };
        let (text, broken) = encoding.decode_without_bom_handling(bytes);
        if !broken && find_kept(&text).is_none() {
            return text.into_owned();
        }
        self.kept = true;
        let (units, rest) = bytes.as_chunks::<2>();
        let units = units.iter().map(|b| if big { u16::from_be_bytes(*b) } else { u16::from_le_bytes(*b) });
        let mut out = String::with_capacity(text.len());
        for letter in char::decode_utf16(units) {
            match letter {
                Ok(letter) if (letter as u32) < HALF => out.push(letter),
                Ok(letter) => out.extend(letter.encode_utf16(&mut [0; 2]).iter().map(|unit| sign_of_half(*unit))),
                Err(half) => out.push(sign_of_half(half.unpaired_surrogate())),
            }
        }
        // The file ends in the middle of a letter.
        out.extend(rest.iter().map(|b| sign_of_byte(*b)));
        out
    }

    fn read_old(&mut self, encoding: &'static Encoding, bytes: &[u8]) -> (String, bool) {
        let (text, broken) = encoding.decode_without_bom_handling(bytes);
        let mut text = text.into_owned();
        if broken {
            self.kept = true;
            text.clear();
            let mut decoder = encoding.new_decoder_without_bom_handling();
            let mut from = 0;
            loop {
                text.reserve((bytes.len() - from).max(4096));
                let (result, read) = decoder.decode_to_string_without_replacement(&bytes[from..], &mut text, true);
                from += read;
                match result {
                    DecoderResult::InputEmpty => break,
                    DecoderResult::OutputFull => {}
                    DecoderResult::Malformed(length, after) => {
                        let end = from - after as usize;
                        text.extend(bytes[end - length as usize..end].iter().map(|b| sign_of_byte(*b)));
                    }
                }
            }
        }
        // Where every byte is a letter of its own there is one way to write it. Chinese, Japanese and Korean are looked
        // at closely.
        let same = encoding.is_single_byte() || self.bytes_of(&text).is_some_and(|back| back == bytes);
        (text, !same)
    }

    /// The text as it would be written. None: it has a letter this encoding has no place for.
    fn bytes_of(&self, text: &str) -> Option<Vec<u8>> {
        let mut out = Vec::with_capacity(text.len());
        let mut writer = Writer::new(*self, &mut out);
        writer.push(text, &mut out);
        writer.finish(&mut out).is_none().then_some(out)
    }

    /// For a file whose bytes are no UTF-8 now: signs in the text that stand for bytes go back into it as bytes, even if
    /// where the text came from has been forgotten since, as it is when a draft is read again.
    pub fn keeping(self, text: &ropey::Rope, old: impl FnOnce() -> Option<Vec<u8>>) -> Self {
        let has = !self.kept && self.is_utf8() && text.chunks().any(|chunk| find_kept(chunk).is_some());
        let kept = self.kept || has && old().is_some_and(|old| std::str::from_utf8(&old).is_err());
        Self { kept, ..self }
    }
}

fn find_kept(text: &str) -> Option<usize> {
    memchr::memmem::find(text.as_bytes(), &KEPT)
}

fn sign_of_byte(byte: u8) -> char {
    char::from_u32(BYTE + byte as u32).unwrap_or(char::REPLACEMENT_CHARACTER)
}

fn sign_of_half(unit: u16) -> char {
    char::from_u32(HALF + (unit as u32).saturating_sub(0xD800)).unwrap_or(char::REPLACEMENT_CHARACTER)
}

/// Whether a letter of the text only stands for bytes that are no letter. To be shown as such.
pub fn is_no_letter(letter: char) -> bool {
    matches!(letter as u32, HALF..=LAST_HALF | BYTE..)
}

fn bytes_of_unit(unit: u16, big: bool) -> [u8; 2] {
    if big { unit.to_be_bytes() } else { unit.to_le_bytes() }
}

/// Turns pieces of text into the bytes of a file.
pub struct Writer {
    charset: Charset,
    encoder: Option<encoding_rs::Encoder>,
    /// A letter this encoding has no place for.
    pub missing: Option<char>,
    /// The half of a letter the file ended with.
    rest: Option<u8>,
}

impl Writer {
    pub fn new(charset: Charset, out: &mut Vec<u8>) -> Self {
        out.extend_from_slice(charset.mark());
        let encoder = match charset.kind {
            Kind::Known(e) if e != UTF_8 => Some(e.new_encoder()),
            _ => None,
        };
        Self { charset, encoder, missing: None, rest: None }
    }

    pub fn push(&mut self, mut text: &str, out: &mut Vec<u8>) {
        while self.charset.kept
            && let Some(at) = find_kept(text)
        {
            self.letters(&text[..at], out);
            let sign = text[at..].chars().next().map_or(0, u32::from);
            match (self.charset.kind, sign) {
                (Kind::Known(_), BYTE..) => out.push(sign as u8),
                // Anywhere but at the end it would tear all letters after it apart.
                (Kind::Utf16 { .. }, BYTE..) => self.rest = Some(sign as u8),
                (Kind::Utf16 { big }, HALF..=LAST_HALF) => {
                    out.extend_from_slice(&bytes_of_unit((sign - HALF + 0xD800) as u16, big));
                }
                _ => self.letters(&text[at..at + 4], out),
            }
            text = &text[at + 4..];
        }
        self.letters(text, out);
    }

    fn letters(&mut self, mut text: &str, out: &mut Vec<u8>) {
        match self.charset.kind {
            Kind::Utf16 { big } => {
                text.encode_utf16().for_each(|unit| out.extend_from_slice(&bytes_of_unit(unit, big)));
            }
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
        out.extend(self.rest);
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
        let text = is_utf8_so_far(sample);
        return !text || zeros * 500 > sample.len();
    }
    let odd = sample.iter().filter(|b| matches!(b, 1..=8 | 14..=26 | 28..=31 | 127)).count();
    odd * 20 > sample.len()
}

/// As much from the beginning as is needed to guess an old encoding: some pages of letters that are not English. A log may
/// have few of them, and it takes a tenth of a second to look at a megabyte.
fn enough_letters(bytes: &[u8]) -> &[u8] {
    const LETTERS: usize = 16 * 1024;
    const PIECE: usize = 4096;
    let (mut letters, mut end) = (0, 0);
    for piece in bytes[..bytes.len().min(1 << 20)].chunks(PIECE) {
        letters += piece.iter().filter(|b| **b >= 0x80).count();
        end += piece.len();
        if letters >= LETTERS {
            break;
        }
    }
    &bytes[..end]
}

/// UTF-8, but the last letter may be cut.
fn is_utf8_so_far(sample: &[u8]) -> bool {
    std::str::from_utf8(sample).map_or_else(|error| error.error_len().is_none(), |_| true)
}

/// UTF-8 with a few broken bytes in it, or cut in the middle of a letter like the rest of a log. In the old encodings
/// hardly any two letters look like UTF-8 by chance. All of the file is looked at: the first broken byte may stand far
/// down.
fn mostly_utf8(bytes: &[u8]) -> bool {
    let cut = bytes.iter().take(3).take_while(|b| matches!(b, 0x80..=0xBF)).count();
    let (mut broken, mut letters, mut last) = (0, 0, &[][..]);
    for chunk in bytes[cut..].utf8_chunks() {
        letters += chunk.valid().bytes().filter(|b| *b >= 0xC0).count();
        last = chunk.invalid();
        broken += !last.is_empty() as usize;
        if broken > 1000 && broken * 10 > letters {
            return false;
        }
    }
    // Something broken in the last piece is the end of the file.
    let cut = last.first().is_some_and(|b| *b >= 0xC0) as usize;
    (broken - cut) * 10 < letters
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

    /// How many lines of a text end with LF alone, with CRLF, and with CR alone.
    pub(crate) fn count(text: &str) -> (usize, usize, usize) {
        let bytes = text.as_bytes();
        let all = memchr::memchr_iter(b'\n', bytes).count();
        let (mut crlf, mut cr) = (0, 0);
        for at in memchr::memchr_iter(b'\r', bytes) {
            match bytes.get(at + 1) {
                Some(b'\n') => crlf += 1,
                _ => cr += 1,
            }
        }
        (all - crlf, crlf, cr)
    }

    /// The text with "\n" at the end of its lines, and what stood there.
    pub fn take(text: String) -> (String, Option<Self>) {
        match Self::count(&text) {
            (0, 0, 0) => (text, None),
            (_, 0, 0) => (text, Some(Self::Lf)),
            (0, _, 0) => (without_cr(text), Some(Self::CrLf)),
            (0, 0, _) => (text.replace('\r', "\n"), Some(Self::Cr)),
            _ => (text, Some(Self::Mixed)),
        }
    }

    /// Writes a piece of the text with its line ends as they are in the file. `after_cr` goes from one piece to the next:
    /// the last one ended with a CR.
    pub fn put(self, text: &str, after_cr: &mut bool, mut write: impl FnMut(&str)) {
        let end = match self {
            Self::Lf | Self::Mixed => return write(text),
            Self::CrLf => "\r\n",
            Self::Cr => "\r",
        };
        // A text that had several kinds until now has some CRs of its own: "\r\n" is one end of a line, not two.
        let bytes = text.as_bytes();
        let mut from = 0;
        for at in memchr::memchr2_iter(b'\r', b'\n', bytes) {
            write(&text[from..at]);
            let before = if at > 0 { bytes[at - 1] == b'\r' } else { *after_cr };
            if bytes[at] == b'\r' || !before {
                write(end);
            }
            from = at + 1;
        }
        write(&text[from..]);
        *after_cr = bytes.last().map_or(*after_cr, |last| *last == b'\r');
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
    use crate::chance::chance;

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
            let mut found = Charset::detect(&bytes, Some("ru")).unwrap();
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
            let mut found = Charset::detect(&bytes, None).unwrap();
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
            ending.put(&plain, &mut false, |piece| back.push_str(piece));
            assert_eq!(back, text);
        }
    }

    #[test]
    fn several_kinds_of_line_ends_become_one_kind() {
        for (ending, wanted) in [(LineEnding::CrLf, "a\r\nb\r\n\r\nc\r\nd"), (LineEnding::Cr, "a\rb\r\rc\rd")] {
            let text = "a\r\nb\n\nc\rd";
            for cut in 0..=text.len() {
                let (mut out, mut after_cr) = (String::new(), false);
                for piece in [&text[..cut], "", &text[cut..]] {
                    ending.put(piece, &mut after_cr, |piece| out.push_str(piece));
                }
                assert_eq!(out, wanted, "cut at {cut}");
            }
        }
    }

    /// What comes out when a file is read and written again.
    fn there_and_back(mut charset: Charset, bytes: &[u8]) -> (String, Vec<u8>, bool) {
        let (text, other) = charset.decode(bytes.to_vec());
        let (plain, ending) = LineEnding::take(text.clone());
        let mut out = Vec::new();
        let mut writer = Writer::new(charset, &mut out);
        ending.unwrap_or(LineEnding::Lf).put(&plain, &mut false, |piece| writer.push(piece, &mut out));
        let missing = writer.finish(&mut out);
        assert!(missing.is_none() || other, "{} cannot be written: {missing:?} {bytes:02X?}", charset.name());
        (text, out, other)
    }

    #[test]
    fn bytes_that_are_no_letters_come_back() {
        let of = |name: &str| Charset::by_name(name).unwrap();
        let without = |name: &str| Charset { bom: false, ..of(name) };
        let samples: [(Charset, &[u8]); 9] = [
            (Charset::UTF8, b"ab\xFFcd \xD0\x9F\xD1 \xF0\x9F\x98"),
            // The signs that stand for bytes, written in the file itself.
            (Charset::UTF8, "a\u{10FF85}\u{10F000}\u{10FFFF}b".as_bytes()),
            (Charset { bom: true, ..Charset::UTF8 }, b"\xEF\xBB\xBF\xEF\xBB\xBFa\xC0"),
            // Halves of pairs, the signs themselves, and an odd byte at the end.
            (without("UTF-16LE"), b"a\0\x00\xD8b\0\x00\xDC\x01\xDC\xFE\xDB\x85\xDFc\0d"),
            (of("UTF-16BE"), b"\xFE\xFF\xD8\x00\0a\xDB\xFF\xDF\x85\x04"),
            (of("windows-1253"), b"\xC1\xAA\xD2 \xFF"),
            (of("windows-1255"), b"\xD9\xDA\xFB\xFC"),
            (of("Shift_JIS"), b"\x82\xA0\x82 \xFF\x81"),
            (of("gb18030"), b"\xC4\xE3\x81\x30\x81a\xFF"),
        ];
        for (charset, bytes) in samples {
            let (text, back, other) = there_and_back(charset, bytes);
            assert_eq!((&back[..], other), (bytes, false), "{} {text:?}", charset.name());
        }
        // One letter written in two ways: the other one comes out, and that is told.
        let (text, back, other) = there_and_back(of("Shift_JIS"), b"\xED\x40\xFA\x5C");
        assert!(other && !text.contains('\u{FFFD}') && back != b"\xED\x40\xFA\x5C", "{text:?} {back:02X?}");
    }

    #[test]
    fn every_byte_of_the_old_encodings_comes_back() {
        let all: Vec<u8> = (0..=255).collect();
        for charset in Charset::offered() {
            let Kind::Known(encoding) = charset.kind else { continue };
            if encoding.is_single_byte() {
                assert_eq!(there_and_back(charset, &all).1, all, "{}", charset.name());
            }
        }
    }

    #[test]
    fn any_file_is_written_as_it_was_read() {
        let pieces: [&[u8]; 16] = [
            b"word ",
            "Привет ".as_bytes(),
            "😄".as_bytes(),
            b"\r\n",
            b"\n",
            b"\r",
            b"\0",
            b"\xFF",
            b"\xD0",
            b"\x9F\x98",
            b"\xEF\xBB\xBF",
            b"\xCF\xF0\xE8\xE2\xE5\xF2 ",
            "\u{10FF80}\u{10F123}".as_bytes(),
            b"\x00\xD8",
            b"h\0i\0",
            b"\x1B$B",
        ];
        for seed in 1..3000 {
            let mut next = chance(seed);
            let mut bytes = Vec::new();
            for _ in 0..next(12) {
                // Mostly a few kinds, so that whole files of one encoding come up too.
                let piece = pieces[next(if seed % 2 == 0 { 6 } else { pieces.len() })];
                bytes.extend_from_slice(piece);
                if next(9) == 0 {
                    bytes.push(next(256) as u8);
                }
            }
            for home in [None, Some("ru")] {
                if let Some(found) = Charset::detect(&bytes, home) {
                    let (text, back, other) = there_and_back(found, &bytes);
                    assert!(other || back == bytes, "{} {bytes:02X?} {text:?}", found.name());
                }
            }
            for charset in Charset::offered() {
                let charset = charset.as_in(&bytes);
                let (text, back, other) = there_and_back(charset, &bytes);
                assert!(other || back == bytes, "{} {bytes:02X?} {text:?}", charset.name());
                let exact = match charset.kind {
                    Kind::Known(encoding) => encoding == UTF_8 || encoding.is_single_byte(),
                    Kind::Utf16 { .. } => true,
                    Kind::Utf32 { .. } => false,
                };
                assert!(!(exact && other), "{} keeps everything: {bytes:02X?}", charset.name());
            }
        }
    }

    #[test]
    fn a_broken_byte_does_not_make_another_encoding_of_a_text() {
        let long = "Строка журнала номер один.\n".repeat(4000);
        let mut far = long.clone().into_bytes();
        assert!(far.len() > 64 * 1024);
        far.push(0xFF);
        far.extend_from_slice("конец\n".as_bytes());
        let cut = &long.as_bytes()[1..long.len() - 2];
        let short = &"Привет ми".as_bytes()[..16];
        let french = ["é été à".as_bytes(), b"\xC3"].concat();
        for bytes in [&far[..], cut, &long.as_bytes()[..long.len() - 3], short, &french] {
            assert!(Charset::detect(bytes, Some("ru")).unwrap().is_utf8(), "{} bytes", bytes.len());
        }
        // What is really old stays what it is.
        for name in ["windows-1251", "KOI8-U", "IBM866"] {
            for text in [PANGRAM.to_string(), PANGRAM.repeat(500), "Моё её ёж, раб.".into()] {
                let bytes = bytes_of(name, &text.replace('—', "-"));
                assert!(!Charset::detect(&bytes, Some("ru")).unwrap().is_utf8(), "{name} {text:.20}");
            }
        }
    }
}
