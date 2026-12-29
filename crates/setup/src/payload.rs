//! The files of BoltText inside of the installer. The installer is built first, and then `bolttext-pack` puts them behind the
//! end of it:
//!
//! ```text
//! [ the installer ][ packed with zstd: length of the list, the list as JSON, the files one after the other ][ 64 bytes ]
//! the 64 bytes: "BTSETUP1", where the packed part begins, how long it is, its SHA-256, "BTPAYEND"
//! ```
//!
//! The installer reads its own file from the end. A signature goes behind all this, and is no part of it: the header of the program
//! says where it begins. The checksum is of the packed bytes and is looked at before anything changes.
//! Each file has one of its own too, which is looked at while the file is written, and shows later which files of an
//! installation are not as they were.

use std::{
    fs::File,
    io::{self, BufReader, BufWriter, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};

use crate::{error::SetupError, sys::Fs};

const BEGIN: [u8; 8] = *b"BTSETUP1";
const END: [u8; 8] = *b"BTPAYEND";
const FOOT: usize = 64;
/// The list is a few hundred bytes long.
const LIST_MAX: u32 = 1 << 20;
const PIECE: usize = 1 << 16;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileEntry {
    pub name: String,
    pub size: u64,
    /// In small letters.
    pub sha256: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Manifest {
    pub version: String,
    pub files: Vec<FileEntry>,
}

impl Manifest {
    /// The size of all files.
    pub fn total(&self) -> u64 {
        self.files.iter().map(|file| file.size).sum()
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// The checksum of what somebody reads, and how much it was.
pub fn sha256_of(mut from: impl Read) -> io::Result<(String, u64)> {
    let mut sum = Counting { to: io::sink(), sum: Sha256::new(), count: 0 };
    let mut piece = vec![0; PIECE];
    loop {
        match from.read(&mut piece)? {
            0 => return Ok((hex(&sum.sum.finalize()), sum.count)),
            read => sum.write_all(&piece[..read])?,
        }
    }
}

/// A plain name of a file, which leads nowhere else.
fn is_plain(name: &str) -> bool {
    !matches!(name, "" | "." | "..") && !name.contains(['/', '\\', ':', '\0']) && name.len() < 200
}

fn damaged(reason: impl ToString) -> SetupError {
    SetupError::Damaged { reason: reason.to_string() }
}

/// Counts what passes, and makes its checksum.
struct Counting<W> {
    to: W,
    sum: Sha256,
    count: u64,
}

impl<W: Write> Write for Counting<W> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let written = self.to.write(bytes)?;
        self.sum.update(&bytes[..written]);
        self.count += written as u64;
        Ok(written)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.to.flush()
    }
}

/// Writes `out`: the installer with the files behind it. `level` is that of zstd.
pub fn pack(setup: &Path, files: &[(String, PathBuf)], version: &str, out: &Path, level: i32) -> io::Result<Manifest> {
    let entry = |(name, path): &(String, PathBuf)| {
        if !is_plain(name) {
            return Err(io::Error::other(format!("{name} is no plain name")));
        }
        let (sha256, size) = sha256_of(File::open(path)?)?;
        Ok(FileEntry { name: name.clone(), size, sha256 })
    };
    let manifest = Manifest { version: version.into(), files: files.iter().map(entry).collect::<Result<_, _>>()? };
    let list = serde_json::to_vec(&manifest)?;

    let new = out.with_extension("partial");
    let mut file = File::create(&new)?;
    let begin = io::copy(&mut File::open(setup)?, &mut file)?;
    let counting = Counting { to: BufWriter::new(file.try_clone()?), sum: Sha256::new(), count: 0 };
    let mut packer = zstd::Encoder::new(counting, level)?;
    // A wider look back than usual: the files are large, and whoever unpacks them has the room.
    packer.window_log(27)?;
    packer.include_checksum(true)?;
    packer.write_all(&(list.len() as u32).to_le_bytes())?;
    packer.write_all(&list)?;
    for (_, path) in files {
        io::copy(&mut File::open(path)?, &mut packer)?;
    }
    let mut packed = packer.finish()?;
    packed.flush()?;
    let Counting { to, sum, count } = packed;
    drop(to);
    // A signature begins at a multiple of eight, and nothing has to be put before it then.
    let uneven = (begin + count) % 8;
    file.write_all(&[0; 8][..((8 - uneven) % 8) as usize])?;
    file.write_all(&BEGIN)?;
    file.write_all(&begin.to_le_bytes())?;
    file.write_all(&count.to_le_bytes())?;
    file.write_all(&sum.finalize())?;
    file.write_all(&END)?;
    file.sync_all()?;
    drop(file);
    std::fs::rename(&new, out)?;
    Ok(manifest)
}

/// What an installer brings.
#[derive(Clone, Debug)]
pub struct Payload {
    setup: PathBuf,
    begin: u64,
    length: u64,
    sha256: String,
    pub manifest: Manifest,
}

impl Payload {
    /// Reads the end of an installer and its list. Nothing: there is nothing behind it. Whether the files are whole says
    /// `verify`.
    pub fn open(setup: &Path) -> Result<Option<Self>, SetupError> {
        let trouble = |source| SetupError::io(setup, source);
        let mut file = File::open(setup).map_err(trouble)?;
        let size = end_of(&mut file).map_err(trouble)?;
        let mut foot = [0; FOOT];
        if size < FOOT as u64 {
            return Ok(None);
        }
        file.seek(SeekFrom::Start(size - FOOT as u64)).and_then(|_| file.read_exact(&mut foot)).map_err(trouble)?;
        if foot[..8] != BEGIN || foot[56..] != END {
            return Ok(None);
        }
        let number = |at: usize| foot[at..at + 8].iter().rev().fold(0, |all, byte| all << 8 | u64::from(*byte));
        let (begin, length) = (number(8), number(16));
        let end = begin.checked_add(length).and_then(|end| end.checked_next_multiple_of(8));
        if end.and_then(|end| end.checked_add(FOOT as u64)) != Some(size) {
            return Err(damaged("its length is wrong"));
        }
        let manifest = Manifest::default();
        let mut this = Self { setup: setup.into(), begin, length, sha256: hex(&foot[24..56]), manifest };
        this.manifest = read_list(&mut this.unpacker()?)?;
        Ok(Some(this))
    }

    fn packed(&self) -> io::Result<impl Read + use<>> {
        let mut file = File::open(&self.setup)?;
        file.seek(SeekFrom::Start(self.begin))?;
        Ok(BufReader::with_capacity(PIECE, file).take(self.length))
    }

    fn unpacker(&self) -> Result<impl Read + use<>, SetupError> {
        let packed = self.packed().map_err(|source| SetupError::io(&self.setup, source))?;
        zstd::Decoder::new(packed).map_err(damaged)
    }

    /// Looks whether the packed bytes are as they were. `on` hears how many of them are read, and how many there are.
    pub fn verify(&self, on: &mut dyn FnMut(u64, u64)) -> Result<(), SetupError> {
        let trouble = |source| SetupError::io(&self.setup, source);
        let (mut packed, mut sum) = (self.packed().map_err(trouble)?, Sha256::new());
        let (mut piece, mut done) = (vec![0; PIECE], 0);
        loop {
            let read = packed.read(&mut piece).map_err(trouble)?;
            if read == 0 {
                break;
            }
            sum.update(&piece[..read]);
            done += read as u64;
            on(done, self.length);
        }
        if hex(&sum.finalize()) == self.sha256 { Ok(()) } else { Err(damaged("the checksum is wrong")) }
    }

    /// Unpacks the files that `to` has a place for, and looks at every one of them. `on` hears how many bytes of all files are
    /// done, and says false to stop. After a mistake it is for the caller to take away what was written.
    pub fn extract(
        &self,
        fs: &dyn Fs,
        to: &dyn Fn(&FileEntry) -> Option<PathBuf>,
        on: &mut dyn FnMut(u64) -> bool,
    ) -> Result<(), SetupError> {
        let mut unpacker = self.unpacker()?;
        if read_list(&mut unpacker)? != self.manifest {
            return Err(damaged("the list has changed"));
        }
        let (mut piece, mut done) = (vec![0; PIECE], 0);
        for entry in &self.manifest.files {
            let place = to(entry);
            let trouble = |source| SetupError::io(place.clone().unwrap_or_default(), source);
            let mut file = place.as_ref().map(|place| fs.create(place)).transpose().map_err(trouble)?;
            let (mut sum, mut left) = (Sha256::new(), entry.size);
            while left > 0 {
                let most = piece.len().min(left as usize);
                let read = unpacker.read(&mut piece[..most]).map_err(damaged)?;
                if read == 0 {
                    return Err(damaged(format!("{} is cut off", entry.name)));
                }
                sum.update(&piece[..read]);
                if let Some(file) = &mut file {
                    file.write_all(&piece[..read]).map_err(trouble)?;
                }
                (left, done) = (left - read as u64, done + read as u64);
                if !on(done) {
                    return Err(SetupError::Cancelled);
                }
            }
            if hex(&sum.finalize()) != entry.sha256 {
                return Err(damaged(format!("{} has a wrong checksum", entry.name)));
            }
            file.map_or(Ok(()), |file| file.finish()).map_err(trouble)?;
        }
        Ok(())
    }
}

/// Where a program ends and its signature begins, if it has one.
fn end_of(file: &mut File) -> io::Result<u64> {
    let size = file.metadata()?.len();
    let mut begin = Vec::new();
    file.seek(SeekFrom::Start(0))?;
    file.take(4096).read_to_end(&mut begin)?;
    let number = |at: usize| Some(u32::from_le_bytes(begin.get(at..at + 4)?.try_into().ok()?));
    let signature = || {
        let header = number(0x3C)? as usize;
        if !begin.starts_with(b"MZ") || begin.get(header..header + 4)? != b"PE\0\0" {
            return None;
        }
        // The fifth of the tables. They stand further on in programs of 64 bits.
        let tables = header + 24 + if begin.get(header + 24..header + 26)? == [0x0B, 0x02] { 112 } else { 96 };
        let (at, length) = (u64::from(number(tables + 32)?), u64::from(number(tables + 36)?));
        (at > 0 && at + length <= size).then_some(at)
    };
    Ok(signature().unwrap_or(size))
}

fn read_list(from: &mut impl Read) -> Result<Manifest, SetupError> {
    let mut length = [0; 4];
    from.read_exact(&mut length).map_err(damaged)?;
    let length = u32::from_le_bytes(length);
    if length > LIST_MAX {
        return Err(damaged("the list is too long"));
    }
    let mut list = vec![0; length as usize];
    from.read_exact(&mut list).map_err(damaged)?;
    let list: Manifest = serde_json::from_slice(&list).map_err(damaged)?;
    if list.files.is_empty() || !list.files.iter().all(|file| is_plain(&file.name)) {
        return Err(damaged("the list has no files"));
    }
    Ok(list)
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::sys::real::RealFs;

    pub const LIST: &str = "# kinds\nMarkdown:101|Markdown|.md:101 .mdx:102\nText:105|Text|.txt:105 .log:106\n\
                            Data:234|Data and settings|.json:136\nCode:235|Source code|.rs:155 .py:200\n";

    /// An installer with a program and the papers in it. What the program is says its version.
    pub fn installer(folder: &Path, version: &str) -> PathBuf {
        let files = [
            ("BoltText.exe", format!("program {version}").repeat(1000)),
            ("types.txt", LIST.into()),
            ("LICENSE.txt", "MIT".into()),
            ("THIRD-PARTY-NOTICES.md", format!("notices {version}").repeat(700)),
        ];
        let from = folder.join(format!("files {version}"));
        std::fs::create_dir_all(&from).unwrap();
        let files = files.map(|(name, text)| {
            std::fs::write(from.join(name), text).unwrap();
            (name.to_string(), from.join(name))
        });
        let setup = from.join("setup.exe");
        std::fs::write(&setup, format!("an installer of {version}")).unwrap();
        let out = folder.join(format!("setup {version}.exe"));
        pack(&setup, &files, version, &out, 1).unwrap();
        out
    }

    #[test]
    fn what_was_packed_comes_out_again() {
        let folder = tempfile::tempdir().unwrap();
        let setup = installer(folder.path(), "0.6.0");
        let payload = Payload::open(&setup).unwrap().unwrap();
        assert_eq!((payload.manifest.version.as_str(), payload.manifest.files.len()), ("0.6.0", 4));
        let mut read = (0, 1);
        payload.verify(&mut |done, all| read = (done, all)).unwrap();
        assert!(read.0 == read.1 && read.0 > 0);
        let (out, mut last) = (tempfile::tempdir().unwrap(), 0);
        let to = |file: &FileEntry| (file.name != "types.txt").then(|| out.path().join(&file.name));
        let done = payload.extract(&RealFs, &to, &mut |done| {
            last = done;
            true
        });
        done.unwrap();
        assert_eq!(last, payload.manifest.total());
        assert_eq!(std::fs::read_to_string(out.path().join("BoltText.exe")).unwrap(), "program 0.6.0".repeat(1000));
        assert!(!out.path().join("types.txt").exists(), "nobody wanted it");
        assert!(matches!(payload.extract(&RealFs, &to, &mut |_| false), Err(SetupError::Cancelled)));
    }

    #[test]
    fn an_installer_without_files_says_so() {
        let folder = tempfile::tempdir().unwrap();
        let setup = folder.path().join("setup.exe");
        for bytes in [vec![7; 500], vec![7; 5]] {
            std::fs::write(&setup, bytes).unwrap();
            assert!(Payload::open(&setup).unwrap().is_none());
        }
    }

    #[test]
    fn a_damaged_one_is_refused() {
        let folder = tempfile::tempdir().unwrap();
        let setup = installer(folder.path(), "0.6.0");
        let whole = std::fs::read(&setup).unwrap();
        let begin = Payload::open(&setup).unwrap().unwrap().begin as usize;
        // Whichever byte it is, in the list, in the files or in the checksum.
        for at in [begin + 5, (begin + whole.len()) / 2, whole.len() - FOOT - 11, whole.len() - 20] {
            let mut bytes = whole.clone();
            bytes[at] ^= 0x5a;
            std::fs::write(&setup, &bytes).unwrap();
            let opened = Payload::open(&setup).and_then(|payload| payload.unwrap().verify(&mut |_, _| {}));
            assert!(matches!(opened, Err(SetupError::Damaged { .. })), "{at}: {opened:?}");
        }
        // A download that was cut short, with the end of another one.
        let cut = [&whole[..whole.len() - 100], &whole[whole.len() - FOOT..]].concat();
        std::fs::write(&setup, cut).unwrap();
        assert!(matches!(Payload::open(&setup), Err(SetupError::Damaged { .. })));
    }

    /// As `signtool` leaves it: the signature stands behind everything, and the header says where.
    #[test]
    fn a_signed_one_is_read_too() {
        let folder = tempfile::tempdir().unwrap();
        let (plain, file, out) = (folder.path().join("a.exe"), folder.path().join("b"), folder.path().join("c.exe"));
        let mut program = vec![0; 1001];
        program[..2].copy_from_slice(b"MZ");
        program[0x3C] = 0x80;
        program[0x80..0x84].copy_from_slice(b"PE\0\0");
        program[0x98..0x9A].copy_from_slice(&[0x0B, 0x02]);
        std::fs::write(&plain, program).unwrap();
        for length in 100..108 {
            std::fs::write(&file, vec![7; length]).unwrap();
            pack(&plain, &[("a.txt".into(), file.clone())], "0.6.0", &out, 1).unwrap();
            let mut bytes = std::fs::read(&out).unwrap();
            assert_eq!(bytes.len() % 8, 0);
            let at = (bytes.len() as u32).to_le_bytes();
            bytes[0x98 + 112 + 32..][..8].copy_from_slice(&[at, 40u32.to_le_bytes()].concat());
            bytes.extend([9; 40]);
            std::fs::write(&out, bytes).unwrap();
            let payload = Payload::open(&out).unwrap().unwrap();
            payload.verify(&mut |_, _| {}).unwrap();
            assert_eq!(payload.manifest.total(), length as u64);
        }
    }

    #[test]
    fn names_lead_nowhere_else() {
        assert!(is_plain("BoltText.exe"));
        for name in ["", "..", "a\\b", "../x", "c:x", "a/b"] {
            assert!(!is_plain(name), "{name}");
        }
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("a");
        std::fs::write(&file, "x").unwrap();
        assert!(pack(&file, &[("..\\a".into(), file.clone())], "1", &folder.path().join("out"), 1).is_err());
    }
}
