//! Opening and saving files.

use std::{
    fs::{self, File},
    io::{self, Read, Write as _},
    path::{Path, PathBuf},
    sync::{
        Arc, Condvar, Mutex, PoisonError,
        atomic::{AtomicUsize, Ordering},
    },
    time::SystemTime,
};

use ropey::Rope;
use serde::{Deserialize, Serialize};

use crate::{
    encoding::{Charset, LineEnding, Writer},
    load::{self, Source},
    markdown::{Doc, Syntax},
};

/// A text larger than this is shown as bytes: it would take several times its size in memory.
const MOST_TEXT: u64 = 3 << 30;

/// When a file was changed and how long it is: enough to notice that somebody else wrote it.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Stamp {
    /// Seconds since 1970, less than nothing before it, and billionths of a second more.
    modified: Option<(i64, u32)>,
    pub len: u64,
}

impl Stamp {
    pub fn of(path: &Path) -> io::Result<Self> {
        fs::metadata(path).map(|meta| Self::from_meta(&meta))
    }

    fn from_meta(meta: &fs::Metadata) -> Self {
        Self { modified: meta.modified().ok().map(moment), len: meta.len() }
    }
}

fn moment(time: SystemTime) -> (i64, u32) {
    match time.duration_since(SystemTime::UNIX_EPOCH) {
        Ok(after) => (after.as_secs() as i64, after.subsec_nanos()),
        // Some disks and archives have files from 1601.
        Err(error) => {
            let before = error.duration();
            let more = (before.subsec_nanos() > 0) as u32;
            (-(before.as_secs() as i64) - more as i64, more * 1_000_000_000 - before.subsec_nanos())
        }
    }
}

/// Whether the file lies in the cloud only. Whoever reads it has it downloaded.
pub fn is_far_away(meta: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use windows_sys::Win32::Storage::FileSystem::{
            FILE_ATTRIBUTE_OFFLINE, FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS, FILE_ATTRIBUTE_RECALL_ON_OPEN,
        };
        let far = FILE_ATTRIBUTE_OFFLINE | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS | FILE_ATTRIBUTE_RECALL_ON_OPEN;
        std::os::windows::fs::MetadataExt::file_attributes(meta) & far != 0
    }
    #[cfg(not(windows))]
    {
        let _ = meta;
        false
    }
}

/// Whether a file lies on another computer, and not on the one where the text lies that speaks of it. Such a file is not
/// even asked for: whoever sent the text would learn who opens it, and Windows would show that computer the password of
/// the person in cipher.
pub fn is_far(path: &Path, text: Option<&Path>) -> bool {
    let there = computer_of(path);
    there.is_some() && there != text.and_then(computer_of)
}

/// The other computer a path leads to, as `\\computer\folder` does, or a device. Nothing for a path on this one.
fn computer_of(path: &Path) -> Option<String> {
    if !cfg!(windows) {
        return None;
    }
    let text = path.to_string_lossy().replace('/', "\\").to_lowercase();
    let rest = match text.strip_prefix(r"\\?\") {
        // Only a long way to write a path with a letter of a disk.
        Some(long) if long.as_bytes().get(1) == Some(&b':') => return None,
        Some(long) => long.strip_prefix(r"unc\").unwrap_or("?"),
        None => text.strip_prefix(r"\\")?,
    };
    Some(rest.split('\\').next().unwrap_or_default().to_string())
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
    /// Saving writes some letters with other bytes than they have now: the encoding has two ways to write them.
    pub damaged: bool,
    /// What the text consists of as Markdown, if whoever has read it has looked at that already, and how.
    pub markdown: Option<(Syntax, Arc<Doc>)>,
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
            markdown: None,
        }
    }
}

/// So much of a large file is shown until the rest is there: more than anybody reads by then.
const BEGINNING: usize = 256 * 1024;

/// The beginning of a large file, up to the end of a line. None: the file is small, or no text, or what its letters are
/// can be told from the whole only.
pub fn beginning(path: &Path, charset: Option<Charset>) -> Option<OpenedText> {
    let file = File::open(path).ok()?;
    let meta = file.metadata().ok()?;
    if meta.len() < load::LARGE as u64 || meta.len() > MOST_TEXT {
        return None;
    }
    let mut bytes = vec![0; BEGINNING];
    let read = load::read_at(&file, 0, &mut bytes).ok()?;
    bytes.truncate(read);
    let charset = charset.map(|c| c.as_in(&bytes)).or_else(|| Charset::detect_plain(&bytes))?;
    let text = charset.decode_beginning(&bytes)?;
    // A line that ends with the piece may go on in the file.
    let end = text.rfind('\n').map_or(text.len(), |at| at + 1);
    let (text, ending) = LineEnding::take(text[..end].to_string());
    Some(OpenedText {
        rope: Rope::from_str(&text),
        charset,
        ending: ending.unwrap_or(LineEnding::native()),
        stamp: Stamp::from_meta(&meta),
        readonly: is_readonly(path, &meta),
        damaged: false,
        markdown: None,
    })
}

/// Reads a file. `charset`: the person said how it is written; otherwise that is found out.
pub fn open(path: &Path, charset: Option<Charset>, home: Option<&str>) -> io::Result<Opened> {
    let mut file = File::open(path)?;
    let meta = file.metadata()?;
    let stamp = Stamp::from_meta(&meta);
    let mut bytes = Vec::new();
    // The beginning alone tells a film from a text, whatever its size.
    (&mut file).take(64 * 1024).read_to_end(&mut bytes)?;
    if meta.len() > MOST_TEXT || charset.is_none() && !Charset::is_text(&bytes) {
        return Ok(Opened::Bytes { stamp });
    }
    // Too little memory is an answer, not the end of the program and of what is open in it.
    let len = meta.len() as usize;
    bytes.try_reserve_exact(len.saturating_sub(bytes.len()))?;
    let opened = |rope, charset, ending: Option<LineEnding>, damaged| {
        let (ending, readonly) = (ending.unwrap_or(LineEnding::native()), is_readonly(path, &meta));
        Ok(Opened::Text(OpenedText { rope, charset, ending, stamp, readonly, damaged, markdown: None }))
    };
    // The beginning of a large file mostly tells how the rest is written. Then the rest is read by all processors at once.
    if len >= load::LARGE
        && let Some(charset) = charset.map(|c| c.as_in(&bytes)).or_else(|| Charset::detect_plain(&bytes))
        && let Some((rope, ending)) = load::load(Source::File(&file), len, charset)?
    {
        return opened(rope, charset, ending, false);
    }
    file.read_to_end(&mut bytes)?;
    let Some(mut charset) = charset.map(|c| c.as_in(&bytes)).or_else(|| Charset::detect(&bytes, home)) else {
        return Ok(Opened::Bytes { stamp });
    };
    if bytes.len() >= load::LARGE
        && let Some((rope, ending)) = load::load(Source::Memory(&bytes), bytes.len(), charset)?
    {
        return opened(rope, charset, ending, false);
    }
    let (text, damaged) = charset.decode(bytes);
    let (text, ending) = LineEnding::take(text);
    opened(load::rope_of(&text), charset, ending, damaged)
}

#[cfg(windows)]
fn is_readonly(_: &Path, meta: &fs::Metadata) -> bool {
    meta.permissions().readonly()
}

/// Whether this person may write into it: a file of the system can be written by somebody, but not by us.
#[cfg(unix)]
fn is_readonly(path: &Path, _: &fs::Metadata) -> bool {
    let Ok(path) = std::ffi::CString::new(path.as_os_str().as_encoded_bytes()) else { return false };
    // SAFETY: a text that ends with a zero, and it lives until the call is over.
    unsafe { libc::access(path.as_ptr(), libc::W_OK) != 0 }
}

#[derive(Debug)]
pub enum SaveError {
    /// The encoding has no place for this letter. Nothing was written.
    Letter(char),
    /// Somebody else has written into the file meanwhile. Nothing was written.
    Behind,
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
            Self::Behind => f.write_str("another program has changed the file"),
            Self::Io(error) => error.fmt(f),
        }
    }
}

/// Writes the text. The old file stays whole until the new one is safely on the disk.
pub fn save(path: &Path, rope: &Rope, charset: Charset, ending: LineEnding) -> Result<Stamp, SaveError> {
    save_over(path, rope, charset, ending, None)
}

/// The same, but only as long as the file is still the one that is known: `was`. It is looked at when the new text is ready
/// to take its place, for a long one is on its way for a while.
pub fn save_over(
    path: &Path,
    rope: &Rope,
    charset: Charset,
    ending: LineEnding,
    was: Option<Stamp>,
) -> Result<Stamp, SaveError> {
    let path = &real(path);
    // From the very beginning: of two savings the later one is to stay.
    let _turn = Turn::wait_for(path);
    let charset = charset.keeping(rope, || fs::read(path).ok());
    let mut bytes = Vec::with_capacity(rope.len() + rope.len() / 16 + 4);
    let mut writer = Writer::new(charset, &mut bytes);
    let mut after_cr = false;
    for chunk in rope.chunks() {
        ending.put(chunk, &mut after_cr, |piece| writer.push(piece, &mut bytes));
    }
    if let Some(letter) = writer.finish(&mut bytes) {
        return Err(SaveError::Letter(letter));
    }
    if was.is_some_and(|was| Stamp::of(path).is_ok_and(|now| now != was)) {
        return Err(SaveError::Behind);
    }
    put(path, &bytes)?;
    Ok(Stamp::of(path)?)
}

/// Writes a whole file anew. The old one stays whole until the new one is safely on the disk.
pub fn write_whole(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let path = &real(path);
    let _turn = Turn::wait_for(path);
    put(path, bytes)
}

/// What a link leads to is written, not the link.
fn real(path: &Path) -> PathBuf {
    let whole = fs::canonicalize(path).ok();
    // The file it leads to may not be there yet.
    let led = || Some(path.parent()?.join(fs::read_link(path).ok()?));
    whole.or_else(led).unwrap_or_else(|| path.to_path_buf())
}

/// Two savings of one file go one after another.
struct Turn(PathBuf);

static BUSY: (Mutex<Vec<PathBuf>>, Condvar) = (Mutex::new(Vec::new()), Condvar::new());

impl Turn {
    fn wait_for(path: &Path) -> Self {
        let mut busy = BUSY.0.lock().unwrap_or_else(PoisonError::into_inner);
        while busy.iter().any(|other| other == path) {
            busy = BUSY.1.wait(busy).unwrap_or_else(PoisonError::into_inner);
        }
        busy.push(path.into());
        Self(path.into())
    }
}

impl Drop for Turn {
    fn drop(&mut self) {
        BUSY.0.lock().unwrap_or_else(PoisonError::into_inner).retain(|path| *path != self.0);
        BUSY.1.notify_all();
    }
}

/// Puts `bytes` into a new file next to `path` and swaps the two.
fn put(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let (beside, mut file) = match new_beside(path) {
        Ok(made) => made,
        // A folder where nothing new may appear, though the file itself may be written.
        Err(error) if error.kind() == io::ErrorKind::PermissionDenied && path.exists() => {
            return File::options().write(true).open(path).and_then(|file| write_over(&file, bytes));
        }
        Err(error) => return Err(error),
    };
    let written = file.write_all(bytes).and_then(|()| file.sync_all());
    drop(file);
    if let Err(error) = written {
        let _ = fs::remove_file(&beside);
        return Err(error);
    }
    let swapped = if !path.exists() {
        fs::rename(&beside, path)
    } else if has_other_names(path) {
        // A new file would have one name only, and under the others the old text would stay.
        Err(io::ErrorKind::Other.into())
    } else {
        swap(&beside, path)
    };
    let Err(error) = swapped else { return Ok(()) };
    if !path.exists() {
        // The swap stopped halfway, or there is no way to the folder any more. The text is not thrown away.
        return fs::rename(&beside, path).map_err(|error| kept_beside(&beside, error));
    }
    // Another program holds the file and lets nobody take it away, but maybe write into it.
    let done = match File::options().write(true).open(path) {
        Ok(file) => write_over(&file, bytes).map_err(|error| kept_beside(&beside, error)),
        Err(denied) => {
            let _ = fs::remove_file(&beside);
            return Err(if error.kind() == io::ErrorKind::Other { denied } else { error });
        }
    };
    if done.is_ok() {
        let _ = fs::remove_file(&beside);
    }
    done
}

/// Says where the whole text lies after the file itself could not be written to its end.
fn kept_beside(beside: &Path, error: io::Error) -> io::Error {
    io::Error::other(format!("{error} → {}", beside.display()))
}

/// Writes into the file itself. It has the room for all of it before the first letter of the old text goes.
fn write_over(mut file: &File, bytes: &[u8]) -> io::Result<()> {
    let old = file.metadata()?.len();
    let new = bytes.len() as u64;
    if new > old
        && let Err(error) = file.set_len(new)
    {
        let _ = file.set_len(old);
        return Err(error);
    }
    file.write_all(bytes)?;
    file.set_len(new)?;
    file.sync_all()
}

/// A new file in the same folder under a name nobody has: there may be one left from a day the power went.
fn new_beside(path: &Path) -> io::Result<(PathBuf, File)> {
    static COUNT: AtomicUsize = AtomicUsize::new(0);
    // A long name has no room for more.
    let name: String = path.file_name().unwrap_or_default().to_string_lossy().chars().take(40).collect();
    loop {
        let number = COUNT.fetch_add(1, Ordering::Relaxed);
        let beside = path.with_file_name(format!(".{name}.{}-{number}.bolttext", std::process::id()));
        match File::create_new(&beside) {
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            made => return made.map(|file| (beside, file)),
        }
    }
}

/// Whether the file lies under several names, in this folder or in others.
#[cfg(windows)]
fn has_other_names(path: &Path) -> bool {
    use std::os::windows::io::AsRawHandle as _;
    use windows_sys::Win32::Storage::FileSystem::{BY_HANDLE_FILE_INFORMATION, GetFileInformationByHandle};
    let Ok(file) = File::open(path) else { return false };
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut info) != 0 && info.nNumberOfLinks > 1 }
}

#[cfg(unix)]
fn has_other_names(path: &Path) -> bool {
    fs::metadata(path).is_ok_and(|meta| std::os::unix::fs::MetadataExt::nlink(&meta) > 1)
}

/// Windows' own swap keeps the owner, the permissions and the date of creation of the old file. When it cannot, the
/// error is that of a file somebody else holds: a plain rename would lose all these.
#[cfg(windows)]
fn swap(new: &Path, old: &Path) -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt as _;
    use windows_sys::Win32::{
        Foundation::{
            ERROR_ACCESS_DENIED, ERROR_LOCK_VIOLATION, ERROR_SHARING_VIOLATION, ERROR_UNABLE_TO_REMOVE_REPLACED,
        },
        Storage::FileSystem::{REPLACEFILE_IGNORE_MERGE_ERRORS, ReplaceFileW},
    };
    let wide = |path: &Path| path.as_os_str().encode_wide().chain(Some(0)).collect::<Vec<u16>>();
    let (old_name, new_name) = (wide(old), wide(new));
    let mut waits = [10, 50, 150].into_iter();
    loop {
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
        if done != 0 {
            return Ok(());
        }
        let error = io::Error::last_os_error();
        match error.raw_os_error().unwrap_or(0) as u32 {
            // The search or the virus scanner of Windows look into a new file for a moment.
            ERROR_SHARING_VIOLATION | ERROR_LOCK_VIOLATION | ERROR_UNABLE_TO_REMOVE_REPLACED => match waits.next() {
                Some(wait) => std::thread::sleep(std::time::Duration::from_millis(wait)),
                None => return Err(error),
            },
            ERROR_ACCESS_DENIED => return Err(error),
            // Network folders and some disks cannot do it: a plain rename does.
            _ => return fs::rename(new, old),
        }
    }
}

/// A new file in the place of the old one: who owns it, who may read it and what else is noted about it goes along. An error
/// where that cannot be done, for a file of somebody else that we may write: then the text goes into the old file itself.
#[cfg(unix)]
fn swap(new: &Path, old: &Path) -> io::Result<()> {
    use std::os::unix::fs::{MetadataExt as _, chown};
    let (was, is) = (fs::metadata(old)?, fs::metadata(new)?);
    if (was.uid(), was.gid()) != (is.uid(), is.gid()) {
        chown(new, Some(was.uid()), Some(was.gid()))?;
    }
    copy_notes(old, new);
    // Some disks, such as a stick from Windows, know no permissions.
    let _ = fs::set_permissions(new, was.permissions());
    fs::rename(new, old)
}

/// Copies what is noted about a file besides its permissions: labels, access lists. What cannot be copied is left out.
#[cfg(target_os = "macos")]
fn copy_notes(from: &Path, to: &Path) {
    let name = |path: &Path| std::ffi::CString::new(path.as_os_str().as_encoded_bytes());
    if let (Ok(from), Ok(to)) = (name(from), name(to)) {
        // SAFETY: two texts that end with a zero, and no state.
        unsafe {
            libc::copyfile(from.as_ptr(), to.as_ptr(), std::ptr::null_mut(), libc::COPYFILE_ACL | libc::COPYFILE_XATTR)
        };
    }
}

#[cfg(all(unix, not(target_os = "macos")))]
fn copy_notes(from: &Path, to: &Path) {
    use std::ffi::{CStr, CString};
    let name = |path: &Path| CString::new(path.as_os_str().as_encoded_bytes());
    let (Ok(from), Ok(to)) = (name(from), name(to)) else { return };
    // SAFETY: names that end with a zero, and rooms whose size is told. A size below zero says that there is nothing.
    unsafe {
        let mut names = vec![0u8; 16 * 1024];
        let length = libc::listxattr(from.as_ptr(), names.as_mut_ptr().cast(), names.len());
        names.truncate(length.max(0) as usize);
        for name in names.split_inclusive(|b| *b == 0).filter_map(|name| CStr::from_bytes_with_nul(name).ok()) {
            let mut value = vec![0u8; 64 * 1024];
            let length = libc::getxattr(from.as_ptr(), name.as_ptr(), value.as_mut_ptr().cast(), value.len());
            if let Ok(length) = usize::try_from(length) {
                libc::setxattr(to.as_ptr(), name.as_ptr(), value.as_ptr().cast(), length, 0);
            }
        }
    }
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
        let done = load::read_at(&self.file, at, &mut out)?;
        out.truncate(done);
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::buffer::{Buffer, Doing, Selection};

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
    fn what_somebody_else_wrote_meanwhile_stays() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.txt");
        fs::write(&path, "one").unwrap();
        let opened = text(&path);
        let again = |was| save_over(&path, &Rope::from_str("ours"), opened.charset, opened.ending, was);
        fs::write(&path, "theirs, and longer").unwrap();
        assert!(matches!(again(Some(opened.stamp)), Err(SaveError::Behind)));
        assert_eq!(fs::read_to_string(&path).unwrap(), "theirs, and longer");
        let stamp = again(None).unwrap();
        assert!(again(Some(stamp)).is_ok());
        assert_eq!((fs::read_to_string(&path).unwrap(), count(&dir)), ("ours".into(), 1));
    }

    /// How many files are in the folder.
    fn count(dir: &tempfile::TempDir) -> usize {
        fs::read_dir(dir.path()).unwrap().count()
    }

    #[test]
    fn only_what_was_edited_changes() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.log");
        let zero = [&b"a log\0 "[..], &b"with words ".repeat(60)].concat();
        let samples: [&[u8]; 6] = [
            // Broken bytes in the middle and a letter cut at the end.
            b"\xD0\x9F\xD1\x80\xD0\xB8\xD0\xB2\xD0\xB5\xD1\x82 \xD0\xBC\xD0\xB8\xD1\x80 one \xFF two\r\n\xD0\xB4\xD0\xB0\xD0",
            b"\xCF\xF0\xE8\xE2\xE5\xF2, \xEC\xE8\xF0! \x98\r\n\xDD\xF2\xEE \xF1\xF2\xE0\xF0\xFB\xE9 \xF4\xE0\xE9\xEB.\r\n",
            b"mixed\r\nends\nhere\rand there\r\n",
            b"\xFF\xFEh\0i\0\x00\xD8 \0t\0h\0e\0r\0e\0\r\0\n\0",
            // A zero in a long text does not make a program of it.
            &zero,
            b"\xEF\xBB\xBFwith a mark\n",
        ];
        for bytes in samples {
            fs::write(&path, bytes).unwrap();
            let opened = text(&path);
            assert!(!opened.damaged);
            let places = opened.rope.to_string().char_indices().map(|(at, _)| at).collect::<Vec<_>>();
            for at in places {
                fs::write(&path, bytes).unwrap();
                let mut buffer = Buffer::new(opened.rope.clone());
                let caret = Selection::caret(at);
                buffer.edit(at..at, "x", caret, Selection::caret(at + 1), Doing::Typing);
                save(&path, buffer.rope(), opened.charset, opened.ending).unwrap();
                let new = fs::read(&path).unwrap();
                let same = |(a, b): &(&u8, &u8)| a == b;
                let before = bytes.iter().zip(&new).take_while(same).count();
                let after = bytes.iter().rev().zip(new.iter().rev()).take_while(same).count();
                let added = new.len() - bytes.len();
                assert!((1..=2).contains(&added) && before + after >= bytes.len(), "at {at}: {new:02X?}");
            }
        }
    }

    #[test]
    fn a_draft_keeps_the_bytes_of_its_file() {
        let dir = tempfile::tempdir().unwrap();
        let (path, draft) = (dir.path().join("a.txt"), dir.path().join("1.txt"));
        let bytes = ["Привет, большой мир ".as_bytes(), b"\xFF!"].concat();
        fs::write(&path, &bytes).unwrap();
        let opened = text(&path);
        // A draft is read as plain UTF-8, so it must be that whatever is in the file.
        save(&draft, &opened.rope, Charset::UTF8, LineEnding::Lf).unwrap();
        let read = fs::read_to_string(&draft).unwrap();
        assert_eq!(read, opened.rope.to_string());
        // Only the name of the encoding is remembered with it.
        save(&path, &Rope::from_str(&read), Charset::UTF8, LineEnding::Lf).unwrap();
        assert_eq!(fs::read(&path).unwrap(), bytes);
    }

    #[test]
    fn a_draft_whose_file_is_gone_still_knows_its_bytes() {
        let dir = tempfile::tempdir().unwrap();
        let (path, draft) = (dir.path().join("a.txt"), dir.path().join("1.txt"));
        let samples: [(&str, &[u8]); 3] = [
            ("UTF-8", b"\xD0 a log that was cut \xFF\n"),
            ("windows-1253", b"\xC1\xAA\xD2 \xFF\n"),
            ("UTF-16LE", b"\xFF\xFEa\0\x00\xD8b\0\n\0c"),
        ];
        for (name, bytes) in samples {
            fs::write(&path, bytes).unwrap();
            let Opened::Text(opened) = open(&path, Charset::by_name(name), None).unwrap() else {
                panic!("this is text")
            };
            save(&draft, &opened.rope, Charset::UTF8, LineEnding::Lf).unwrap();
            // What is remembered beside a draft.
            let (bom, kept) = (opened.charset.bom, opened.charset.kept);
            assert!(kept, "{name}");
            fs::remove_file(&path).unwrap();
            let text = Rope::from_str(&fs::read_to_string(&draft).unwrap());
            let mut charset = Charset::by_name(name).unwrap();
            (charset.bom, charset.kept) = (bom, kept);
            save(&path, &text, charset, opened.ending).unwrap();
            assert_eq!(fs::read(&path).unwrap(), bytes, "{name}");
        }
    }

    #[test]
    fn a_stamp_can_be_written_down() {
        use std::time::Duration;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.txt");
        fs::write(&path, "a").unwrap();
        let stamp = Stamp::of(&path).unwrap();
        assert!(stamp.modified.is_some());
        let of = |stamp: &Stamp| serde_json::from_str::<Stamp>(&serde_json::to_string(stamp).unwrap()).unwrap();
        assert_eq!(of(&stamp), stamp);
        let begin = SystemTime::UNIX_EPOCH;
        // Windows counts in tenths of a millionth.
        assert_eq!(moment(begin + Duration::new(5, 700)), (5, 700));
        assert_eq!(moment(begin - Duration::from_secs(5)), (-5, 0));
        assert_eq!(moment(begin - Duration::from_millis(5_250)), (-6, 750_000_000));
        let old = Stamp { modified: Some(moment(begin - Duration::from_secs(11_644_473_600))), len: 1 };
        assert_eq!(of(&old), old);
    }

    #[test]
    fn a_file_with_several_line_ends_gets_the_kind_that_is_asked_for() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.txt");
        fs::write(&path, "a\r\nb\nc\rd").unwrap();
        let opened = text(&path);
        save(&path, &opened.rope, opened.charset, LineEnding::CrLf).unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"a\r\nb\r\nc\r\nd");
    }

    #[test]
    fn a_file_with_two_names_keeps_both() {
        let dir = tempfile::tempdir().unwrap();
        let (one, two) = (dir.path().join("one.txt"), dir.path().join("two.txt"));
        fs::write(&one, "a long old text").unwrap();
        fs::hard_link(&one, &two).unwrap();
        for new in ["short", "a text longer than the first one was"] {
            write_whole(&one, new.as_bytes()).unwrap();
            assert_eq!(fs::read_to_string(&two).unwrap(), new);
        }
        assert_eq!(count(&dir), 2, "nothing is left beside the file");
    }

    #[test]
    fn a_link_stays_a_link() {
        let dir = tempfile::tempdir().unwrap();
        let (file, link) = (dir.path().join("file.txt"), dir.path().join("link.txt"));
        #[cfg(windows)]
        let made = std::os::windows::fs::symlink_file("file.txt", &link);
        #[cfg(unix)]
        let made = std::os::unix::fs::symlink("file.txt", &link);
        if made.is_err() {
            // Windows lets only developers make them.
            return;
        }
        for text in ["the file was not there yet", "now it is"] {
            write_whole(&link, text.as_bytes()).unwrap();
            assert_eq!(fs::read_to_string(&file).unwrap(), text);
            assert!(fs::symlink_metadata(&link).unwrap().is_symlink());
        }
    }

    #[test]
    fn a_very_long_name_is_no_hindrance() {
        let dir = tempfile::tempdir().unwrap();
        // The most a name may have: 255 letters on Windows, 255 bytes elsewhere.
        let name = "я".repeat(if cfg!(windows) { 250 } else { 125 }) + ".txt";
        let path = dir.path().join(name);
        for text in ["new", "changed"] {
            write_whole(&path, text.as_bytes()).unwrap();
            assert_eq!(fs::read_to_string(&path).unwrap(), text);
        }
        assert_eq!(count(&dir), 1);
    }

    #[test]
    fn savings_at_the_same_time_do_not_trip_over_each_other() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.txt");
        let texts: Vec<String> = (0..12).map(|n| format!("{n} ").repeat(20_000)).collect();
        std::thread::scope(|all| {
            for text in &texts {
                all.spawn(|| save(&path, &Rope::from_str(text), Charset::UTF8, LineEnding::Lf).unwrap());
            }
        });
        assert!(texts.contains(&fs::read_to_string(&path).unwrap()));
        assert_eq!(count(&dir), 1);
    }

    #[test]
    fn what_may_not_be_written_stays_as_it_is() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.txt");
        fs::write(&path, "old").unwrap();
        let rights = fs::metadata(&path).unwrap().permissions();
        let mut only_read = rights.clone();
        only_read.set_readonly(true);
        fs::set_permissions(&path, only_read).unwrap();
        let saved = write_whole(&path, b"new");
        fs::set_permissions(&path, rights).unwrap();
        // Elsewhere the folder decides who may replace a file.
        if cfg!(windows) {
            assert_eq!(saved.unwrap_err().kind(), io::ErrorKind::PermissionDenied);
            assert_eq!(fs::read_to_string(&path).unwrap(), "old");
        }
        assert_eq!(count(&dir), 1);
        assert!(write_whole(&dir.path().join("no such folder/a.txt"), b"new").is_err());
    }

    /// Others who hold a file let us read it, write it or take it away, or not.
    #[cfg(windows)]
    #[test]
    fn a_file_another_program_holds() {
        use std::os::windows::fs::OpenOptionsExt as _;
        const READ: u32 = 1;
        const WRITE: u32 = 2;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.txt");
        fs::write(&path, "a rather long old text").unwrap();
        // Most programs open files like this: they may be written, but not replaced.
        let held = File::options().read(true).share_mode(READ | WRITE).open(&path).unwrap();
        write_whole(&path, b"new").unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "new");
        drop(held);
        let held = File::options().read(true).share_mode(READ).open(&path).unwrap();
        assert!(write_whole(&path, b"newer").is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "new");
        drop(held);
        write_whole(&path, b"newer").unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "newer");
        assert_eq!(count(&dir), 1);
    }

    #[cfg(windows)]
    #[test]
    fn what_belongs_to_the_old_file_stays() {
        use std::os::windows::fs::{MetadataExt as _, OpenOptionsExt as _};
        const HIDDEN: u32 = 2;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.txt");
        File::options().write(true).create_new(true).attributes(HIDDEN).open(&path).unwrap();
        let note = dir.path().join("a.txt:note");
        let mut stream = File::options().write(true).create(true).truncate(false).open(&note).unwrap();
        stream.write_all(b"a stream of its own").unwrap();
        drop(stream);
        let made = fs::metadata(&path).unwrap().creation_time();
        std::thread::sleep(std::time::Duration::from_millis(30));
        write_whole(&path, b"new").unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "new");
        assert_eq!(fs::read_to_string(&note).unwrap(), "a stream of its own");
        let meta = fs::metadata(&path).unwrap();
        assert_eq!((meta.creation_time(), meta.file_attributes() & HIDDEN), (made, HIDDEN));
    }

    #[cfg(windows)]
    #[test]
    fn other_computers_are_told_by_the_path() {
        let of = |path: &str| computer_of(Path::new(path));
        assert_eq!(of(r"\\Nas\docs\a.png").as_deref(), Some("nas"));
        assert_eq!(of("//nas/docs/a.png").as_deref(), Some("nas"));
        assert_eq!(of(r"/\nas/docs").as_deref(), Some("nas"));
        assert_eq!(of(r"\\?\UNC\nas\docs").as_deref(), Some("nas"));
        assert_eq!(of(r"\\?\GLOBALROOT\Device\Mup\nas\docs").as_deref(), Some("?"));
        assert_eq!(of(r"\\.\pipe\a").as_deref(), Some("."));
        assert_eq!((of(r"C:\a.png"), of(r"\\?\C:\a.png"), of("a.png"), of("/a.png")), (None, None, None, None));
        // From a text on the same computer it is no news to it.
        let far = |path: &str, text: &str| is_far(Path::new(path), Some(Path::new(text)));
        assert!(!far(r"\\nas\a.png", r"\\NAS\docs\a.md") && !far(r"C:\a.png", r"\\nas\docs\a.md"));
        assert!(far(r"\\nas\a.png", r"\\other\a.md") && far(r"\\nas\a.png", r"C:\a.md"));
        assert!(is_far(Path::new(r"\\nas\a.png"), None));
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

    #[cfg(unix)]
    #[test]
    fn what_is_known_about_a_file_outlives_saving() {
        use std::os::unix::fs::{MetadataExt as _, PermissionsExt as _};
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.sh");
        fs::write(&path, "a longer text that was here").unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o750)).unwrap();
        write_whole(&path, b"new").unwrap();
        assert_eq!((fs::read(&path).unwrap(), fs::metadata(&path).unwrap().mode() & 0o777), (b"new".to_vec(), 0o750));
        // The second name of a file goes on naming the same one.
        let other = dir.path().join("other.sh");
        fs::hard_link(&path, &other).unwrap();
        write_whole(&path, b"x").unwrap();
        assert_eq!(fs::read(&other).unwrap(), b"x");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 2, "nothing is left beside them");
        // A file that is not ours to write says so.
        fs::set_permissions(&path, fs::Permissions::from_mode(0o440)).unwrap();
        // SAFETY: only tells a number. Root may write everything.
        let root = unsafe { libc::geteuid() } == 0;
        assert_eq!(text(&path).readonly, !root);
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
