//! Opening and saving files.

use std::{
    fs::{self, File},
    io::{self, Read, Write as _},
    path::{Path, PathBuf},
    time::SystemTime,
};

use ropey::Rope;

use crate::encoding::{Charset, LineEnding, Writer};

/// A text larger than this is shown as bytes: it would take several times its size in memory.
const MOST_TEXT: u64 = 3 << 30;

/// When a file was changed and how long it is: enough to notice that somebody else wrote it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Stamp {
    modified: Option<SystemTime>,
    pub len: u64,
}

impl Stamp {
    pub fn of(path: &Path) -> io::Result<Self> {
        fs::metadata(path).map(|m| Self { modified: m.modified().ok(), len: m.len() })
    }
}

pub enum Opened {
    Text(OpenedText),
    /// No text, or too much of it: to be looked at byte by byte.
    Bytes {
        stamp: Stamp,
    },
}

pub struct OpenedText {
    pub rope: Rope,
    pub charset: Charset,
    pub ending: LineEnding,
    pub stamp: Stamp,
    pub readonly: bool,
    /// Some bytes meant nothing in this encoding. Saving would lose them.
    pub damaged: bool,
}

impl OpenedText {
    /// A text that comes from no file.
    pub fn of(text: &str) -> Self {
        Self {
            rope: Rope::from_str(text),
            charset: Charset::UTF8,
            ending: LineEnding::native(),
            stamp: Stamp { modified: None, len: text.len() as u64 },
            readonly: false,
            damaged: false,
        }
    }
}

/// Reads a file. `charset`: the person said how it is written; otherwise that is found out.
pub fn open(path: &Path, charset: Option<Charset>, home: Option<&str>) -> io::Result<Opened> {
    let mut file = File::open(path)?;
    let meta = file.metadata()?;
    let stamp = Stamp { modified: meta.modified().ok(), len: meta.len() };
    let mut bytes = Vec::new();
    // The beginning alone tells a film from a text, whatever its size.
    (&mut file).take(64 * 1024).read_to_end(&mut bytes)?;
    if charset.is_none() && (!Charset::is_text(&bytes) || meta.len() > MOST_TEXT) {
        return Ok(Opened::Bytes { stamp });
    }
    bytes.reserve_exact((meta.len() as usize).saturating_sub(bytes.len()));
    file.read_to_end(&mut bytes)?;
    let Some(charset) = charset.map(|c| c.as_in(&bytes)).or_else(|| Charset::detect(&bytes, home)) else {
        return Ok(Opened::Bytes { stamp });
    };
    let (text, damaged) = charset.decode(bytes);
    let (text, ending) = LineEnding::take(text);
    Ok(Opened::Text(OpenedText {
        rope: Rope::from_str(&text),
        charset,
        ending: ending.unwrap_or(LineEnding::native()),
        stamp,
        readonly: meta.permissions().readonly(),
        damaged,
    }))
}

#[derive(Debug)]
pub enum SaveError {
    /// The encoding has no place for this letter. Nothing was written.
    Letter(char),
    Io(io::Error),
}

impl From<io::Error> for SaveError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

impl std::fmt::Display for SaveError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Letter(letter) => write!(f, "the encoding has no “{letter}”"),
            Self::Io(error) => error.fmt(f),
        }
    }
}

/// Writes the text. The old file stays whole until the new one is safely on the disk.
pub fn save(path: &Path, rope: &Rope, charset: Charset, ending: LineEnding) -> Result<Stamp, SaveError> {
    let mut bytes = Vec::with_capacity(rope.len() + rope.len() / 16 + 4);
    let mut writer = Writer::new(charset, &mut bytes);
    for chunk in rope.chunks() {
        ending.put(chunk, |piece| writer.push(piece, &mut bytes));
    }
    if let Some(letter) = writer.finish(&mut bytes) {
        return Err(SaveError::Letter(letter));
    }
    // What a link leads to is written, not the link.
    let path = &fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    write_whole(path, &bytes)?;
    Ok(Stamp::of(path)?)
}

/// Puts `bytes` into a new file next to `path` and swaps the two.
pub fn write_whole(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let beside = beside(path);
    let written = File::create_new(&beside).and_then(|mut file| {
        file.write_all(bytes)?;
        file.sync_all()
    });
    if let Err(error) = written {
        let _ = fs::remove_file(&beside);
        // A folder where nothing new may appear, though the file itself may be written.
        return if path.exists() && error.kind() == io::ErrorKind::PermissionDenied {
            fs::write(path, bytes)
        } else {
            Err(error)
        };
    }
    let swapped = if path.exists() { swap(&beside, path) } else { fs::rename(&beside, path) };
    if swapped.is_err() {
        let _ = fs::remove_file(&beside);
    }
    swapped
}

fn beside(path: &Path) -> PathBuf {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    path.with_file_name(format!(".{name}.{}.letterpin", std::process::id()))
}

/// Windows' own swap keeps the owner, the permissions and the date of creation of the old file.
#[cfg(windows)]
fn swap(new: &Path, old: &Path) -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt as _;
    use windows_sys::Win32::Storage::FileSystem::{REPLACEFILE_IGNORE_MERGE_ERRORS, ReplaceFileW};
    let wide = |path: &Path| path.as_os_str().encode_wide().chain(Some(0)).collect::<Vec<u16>>();
    let (old_name, new_name) = (wide(old), wide(new));
    let done = unsafe {
        ReplaceFileW(
            old_name.as_ptr(),
            new_name.as_ptr(),
            std::ptr::null(),
            REPLACEFILE_IGNORE_MERGE_ERRORS,
            std::ptr::null(),
            std::ptr::null(),
        )
    };
    // Network folders and some disks cannot do it: a plain rename does.
    if done != 0 { Ok(()) } else { fs::rename(new, old) }
}

#[cfg(not(windows))]
fn swap(new: &Path, old: &Path) -> io::Result<()> {
    if let Ok(meta) = fs::metadata(old) {
        let _ = fs::set_permissions(new, meta.permissions());
    }
    fs::rename(new, old)
}

/// A file read a piece at a time, for looking at its bytes.
pub struct Bytes {
    file: File,
    pub len: u64,
}

impl Bytes {
    pub fn open(path: &Path) -> io::Result<Self> {
        let file = File::open(path)?;
        let len = file.metadata()?.len();
        Ok(Self { file, len })
    }

    pub fn read(&self, at: u64, count: usize) -> io::Result<Vec<u8>> {
        let mut out = vec![0; count.min(self.len.saturating_sub(at) as usize)];
        let mut done = 0;
        while done < out.len() {
            #[cfg(windows)]
            let read = std::os::windows::fs::FileExt::seek_read(&self.file, &mut out[done..], at + done as u64)?;
            #[cfg(unix)]
            let read = std::os::unix::fs::FileExt::read_at(&self.file, &mut out[done..], at + done as u64)?;
            if read == 0 {
                break;
            }
            done += read;
        }
        out.truncate(done);
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(path: &Path) -> OpenedText {
        match open(path, None, Some("ru")).unwrap() {
            Opened::Text(text) => text,
            Opened::Bytes { .. } => panic!("this is text"),
        }
    }

    #[test]
    fn what_was_not_touched_is_saved_byte_for_byte() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("файл.txt");
        let samples: [&[u8]; 6] = [
            "Привет\r\nмир\r\n".as_bytes(),
            b"\xEF\xBB\xBFwith a mark\n",
            b"\xCF\xF0\xE8\xE2\xE5\xF2, \xEC\xE8\xF0! \xDD\xF2\xEE \xF1\xF2\xE0\xF0\xFB\xE9 \xF4\xE0\xE9\xEB.\r\n",
            b"mixed\r\nends\nhere\r\n",
            b"\xFF\xFEh\0i\0\r\0\n\0",
            b"",
        ];
        for bytes in samples {
            fs::write(&path, bytes).unwrap();
            let opened = text(&path);
            assert!(!opened.damaged);
            save(&path, &opened.rope, opened.charset, opened.ending).unwrap();
            assert_eq!(fs::read(&path).unwrap(), bytes);
        }
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1, "nothing is left beside the file");
    }

    #[test]
    fn a_named_encoding_adds_no_mark() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.txt");
        for bytes in [&b"h\0i\0"[..], b"\xFF\xFEh\0i\0"] {
            fs::write(&path, bytes).unwrap();
            let Opened::Text(opened) = open(&path, Charset::by_name("UTF-16LE"), None).unwrap() else {
                panic!("this is text")
            };
            assert_eq!(opened.rope.to_string(), "hi");
            save(&path, &opened.rope, opened.charset, LineEnding::Lf).unwrap();
            assert_eq!(fs::read(&path).unwrap(), bytes);
        }
    }

    #[test]
    fn a_letter_the_encoding_lacks_leaves_the_file_alone() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.txt");
        fs::write(&path, "старое").unwrap();
        let failed = save(&path, &Rope::from_str("日本"), Charset::by_name("windows-1251").unwrap(), LineEnding::Lf);
        assert!(matches!(failed, Err(SaveError::Letter('日'))));
        assert_eq!(fs::read_to_string(&path).unwrap(), "старое");
    }

    #[test]
    fn bytes_are_read_from_the_middle() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.bin");
        fs::write(&path, (0..=255).collect::<Vec<u8>>()).unwrap();
        assert!(matches!(open(&path, None, None).unwrap(), Opened::Bytes { .. }));
        let bytes = Bytes::open(&path).unwrap();
        assert_eq!(bytes.read(250, 16).unwrap(), [250, 251, 252, 253, 254, 255]);
    }
}
