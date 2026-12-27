//! Folders: what is in them and in which order, and moving things about in them without ever writing over anything.

use std::{
    collections::HashSet,
    fs, io,
    path::{Path, PathBuf},
    time::SystemTime,
};

use ignore::gitignore::{Gitignore, GitignoreBuilder};

/// Names that are not to be seen, written as in `.gitignore`.
pub struct Excluded(Gitignore);

impl Excluded {
    pub fn new(root: &Path, patterns: &[String]) -> Self {
        let mut builder = GitignoreBuilder::new(root);
        for pattern in patterns.iter().filter(|p| !p.trim().is_empty()) {
            // A pattern that cannot be read hides nothing.
            let _ = builder.add_line(None, pattern.trim());
        }
        Self(builder.build().unwrap_or_else(|_| Gitignore::empty()))
    }

    pub fn hides(&self, path: &Path, folder: bool) -> bool {
        self.0.matched(path, folder).is_ignore()
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Order {
    #[default]
    Name,
    Created,
    Modified,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub path: PathBuf,
    pub name: String,
    pub depth: usize,
    pub folder: bool,
}

/// What a folder holds, folders first, and what the open ones among them hold.
pub fn list(root: &Path, open: &HashSet<PathBuf>, order: Order, descending: bool, excluded: &Excluded) -> Vec<Entry> {
    let mut entries = Vec::new();
    list_into(root, 0, open, order, descending, excluded, &mut entries);
    entries
}

fn list_into(
    folder: &Path,
    depth: usize,
    open: &HashSet<PathBuf>,
    order: Order,
    descending: bool,
    excluded: &Excluded,
    entries: &mut Vec<Entry>,
) {
    let mut inside: Vec<(Entry, SystemTime)> = fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let (path, name) = (entry.path(), entry.file_name().to_string_lossy().into_owned());
            let kind = entry.file_type().ok()?;
            let folder = kind.is_dir() || (kind.is_symlink() && path.is_dir());
            if matches!(&*name, ".git" | "desktop.ini" | ".DS_Store" | "Thumbs.db") || excluded.hides(&path, folder) {
                return None;
            }
            let time = match order {
                Order::Name => None,
                Order::Created => entry.metadata().and_then(|m| m.created()).ok(),
                Order::Modified => entry.metadata().and_then(|m| m.modified()).ok(),
            };
            Some((Entry { path, name, depth, folder }, time.unwrap_or(SystemTime::UNIX_EPOCH)))
        })
        .collect();
    inside.sort_by_cached_key(|(entry, _)| natural(&entry.name));
    if order != Order::Name {
        // The latest first is what one expects of time.
        inside.sort_by_key(|(_, time)| std::cmp::Reverse(*time));
    }
    if descending {
        inside.reverse();
    }
    inside.sort_by_key(|(entry, _)| !entry.folder);
    for (entry, _) in inside {
        let inner = (entry.folder && depth < 40 && open.contains(&entry.path)).then(|| entry.path.clone());
        entries.push(entry);
        if let Some(inner) = inner {
            list_into(&inner, depth + 1, open, order, descending, excluded, entries);
        }
    }
}

/// Names in the order people expect: "2" before "10".
pub(crate) fn natural(name: &str) -> Vec<(u8, u64, String)> {
    let mut parts = Vec::new();
    let lower = name.to_lowercase();
    let mut rest = lower.as_str();
    while let Some(first) = rest.chars().next() {
        let digits = first.is_ascii_digit();
        let end = rest.find(|c: char| c.is_ascii_digit() != digits).unwrap_or(rest.len());
        let (part, tail) = rest.split_at(end);
        parts.push(if digits {
            (0, part.parse().unwrap_or(u64::MAX), String::new())
        } else {
            (1, 0, part.to_string())
        });
        rest = tail;
    }
    parts
}

/// Whether Windows takes this as the name of a file.
pub fn is_name(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or_default().trim_end().to_ascii_uppercase();
    let device = matches!(&*stem, "CON" | "PRN" | "AUX" | "NUL")
        || (stem.len() == 4
            && (stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.as_bytes()[3].is_ascii_digit());
    !name.trim().is_empty()
        && !device
        && !name.ends_with(['.', ' '])
        && !name.chars().any(|c| c.is_control() || r#"\/:*?"<>|"#.contains(c))
}

/// A path in `folder` nobody has yet: "name.md", then "name 2.md" and so on.
pub fn free(folder: &Path, name: &str) -> PathBuf {
    let first = folder.join(name);
    if !first.exists() {
        return first;
    }
    let (stem, extension) = match name.rfind('.').filter(|at| *at > 0) {
        Some(at) => name.split_at(at),
        None => (name, ""),
    };
    (2..).map(|n| folder.join(format!("{stem} {n}{extension}"))).find(|p| !p.exists()).expect("numbers do not end")
}

/// Moves or renames, on the same disk or to another one. Whatever is there already stays there.
pub fn rename(from: &Path, to: &Path) -> io::Result<()> {
    let same = is_same(from, to);
    if !same && to.exists() {
        return Err(io::ErrorKind::AlreadyExists.into());
    }
    if to.starts_with(from) && !same {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    match fs::rename(from, to) {
        Err(error) if error.kind() == io::ErrorKind::CrossesDevices => {
            copy(from, to)?;
            if from.is_dir() { fs::remove_dir_all(from) } else { fs::remove_file(from) }
        }
        done => done,
    }
}

/// Only capital letters differ, and for this disk both names are one file. On another disk "a.md" and "A.md" may be two.
fn is_same(from: &Path, to: &Path) -> bool {
    let small = |path: &Path| path.to_string_lossy().to_lowercase();
    #[cfg(unix)]
    let one = |path: &Path| -> io::Result<(u64, u64)> {
        use std::os::unix::fs::MetadataExt as _;
        let meta = fs::symlink_metadata(path)?;
        Ok((meta.dev(), meta.ino()))
    };
    #[cfg(not(unix))]
    let one = |path: &Path| fs::canonicalize(path);
    small(from) == small(to)
        && match (one(from), one(to)) {
            (Ok(from), Ok(to)) => from == to,
            _ => cfg!(windows),
        }
}

/// Copies a file, or a folder with all that is in it. What could not be copied to its end is taken away again: half a
/// file under the right name would pass for the whole.
pub fn copy(from: &Path, to: &Path) -> io::Result<()> {
    // Into itself, maybe by way of a link or in other capital letters.
    let real = |path: &Path| fs::canonicalize(path).ok();
    let inside = || Some(real(to.parent()?)?.starts_with(real(from)?));
    if to.starts_with(from) || inside().unwrap_or(false) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    copy_into(from, to, &mut Vec::new())
}

/// All of it is on the disk when this comes back: whoever moves a file to a stick throws the first one away then, and may
/// pull the stick out.
fn copy_file(from: &Path, to: &Path) -> io::Result<()> {
    let length = fs::copy(from, to)?;
    let written = fs::File::options().write(true).open(to).and_then(|file| file.sync_all());
    match written {
        // A file that nobody may write into cannot be asked. It is there.
        Err(error) if error.kind() == io::ErrorKind::PermissionDenied => {}
        done => done?,
    }
    if fs::metadata(to)?.len() != length { Err(io::ErrorKind::WriteZero.into()) } else { Ok(()) }
}

/// `above` are the folders this one stands in, by their real names.
fn copy_into(from: &Path, to: &Path, above: &mut Vec<PathBuf>) -> io::Result<()> {
    if !from.is_dir() {
        if to.exists() {
            return Err(io::ErrorKind::AlreadyExists.into());
        }
        return copy_file(from, to).inspect_err(|_| drop(fs::remove_file(to)));
    }
    let real = fs::canonicalize(from).unwrap_or_else(|_| from.to_path_buf());
    if above.contains(&real) {
        // A link back to where we came from: this copy would never end.
        return Ok(());
    }
    fs::create_dir(to)?;
    above.push(real);
    let copied = fs::read_dir(from).and_then(|mut entries| {
        entries.try_for_each(|entry| {
            let entry = entry?;
            copy_into(&entry.path(), &to.join(entry.file_name()), above)
        })
    });
    above.pop();
    copied.inspect_err(|_| drop(fs::remove_dir_all(to)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_in_names_are_counted() {
        let mut names = vec!["глава 10.md", "Глава 2.md", "глава 1.md", "a.txt"];
        names.sort_by_cached_key(|n| natural(n));
        assert_eq!(names, ["a.txt", "глава 1.md", "Глава 2.md", "глава 10.md"]);
    }

    #[test]
    fn a_folder_is_listed_with_its_open_folders() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        for name in ["b.md", "a.md", "node_modules/x.js", "inside/deep/z.txt", "inside/2.md", "inside/10.md"] {
            fs::create_dir_all(root.join(name).parent().unwrap()).unwrap();
            fs::write(root.join(name), "").unwrap();
        }
        let names = |open: &[&str], descending| {
            let open = open.iter().map(|p| root.join(p)).collect();
            let excluded = Excluded::new(root, &["node_modules".into(), " ".into()]);
            let entries = list(root, &open, Order::Name, descending, &excluded);
            entries.iter().map(|e| format!("{}{}", " ".repeat(e.depth), e.name)).collect::<Vec<_>>()
        };
        assert_eq!(names(&[], false), ["inside", "a.md", "b.md"]);
        assert_eq!(names(&["inside"], false), ["inside", " deep", " 2.md", " 10.md", "a.md", "b.md"]);
        assert_eq!(names(&[], true), ["inside", "b.md", "a.md"]);
    }

    #[test]
    fn nothing_is_ever_written_over() {
        let dir = tempfile::tempdir().unwrap();
        let at = |name: &str| dir.path().join(name);
        fs::write(at("a.md"), "a").unwrap();
        fs::write(at("b.md"), "b").unwrap();
        assert!(rename(&at("a.md"), &at("b.md")).is_err() && copy(&at("a.md"), &at("b.md")).is_err());
        assert_eq!(fs::read(at("b.md")).unwrap(), b"b");
        rename(&at("a.md"), &at("A.md")).unwrap();
        // Where these are two files, one does not take the place of the other.
        fs::write(at("a.md"), "another").unwrap();
        if fs::read(at("A.md")).unwrap() == b"a" {
            assert!(rename(&at("a.md"), &at("A.md")).is_err());
            assert_eq!(fs::read(at("A.md")).unwrap(), b"a");
        }
        assert_eq!(free(dir.path(), "b.md"), at("b 2.md"));
        fs::create_dir(at("folder")).unwrap();
        rename(&at("b.md"), &at("folder/b.md")).unwrap();
        assert!(rename(&at("folder"), &at("folder/folder")).is_err(), "not into itself");
        assert!(copy(&at("folder"), &at("folder/copy")).is_err());
        assert!(!cfg!(windows) || copy(&at("folder"), &at("FOLDER/copy")).is_err());
        copy(&at("folder"), &free(dir.path(), "folder")).unwrap();
        assert_eq!(fs::read(at("folder 2/b.md")).unwrap(), b"b");
    }

    #[test]
    fn two_files_whose_names_differ_in_a_capital_letter() {
        let dir = tempfile::tempdir().unwrap();
        let (small, large) = (dir.path().join("a.md"), dir.path().join("A.md"));
        fs::write(&small, "small").unwrap();
        fs::write(&large, "large").unwrap();
        if fs::read(&small).unwrap() == b"large" {
            // One file for this disk: the name changes.
            rename(&small, &large).unwrap();
            let entry = fs::read_dir(dir.path()).unwrap().next().unwrap().unwrap();
            assert_eq!(entry.file_name(), "A.md");
        } else {
            assert!(rename(&small, &large).is_err());
            assert_eq!(fs::read(&large).unwrap(), b"large");
        }
    }

    #[test]
    fn a_copy_that_failed_leaves_nothing_behind() {
        let dir = tempfile::tempdir().unwrap();
        let at = |name: &str| dir.path().join(name);
        fs::create_dir_all(at("folder/inside")).unwrap();
        fs::write(at("folder/inside/a.md"), "a").unwrap();
        assert!(copy(&at("no such file"), &at("copy")).is_err() && !at("copy").exists());
        // A folder that is there already is not ours to take away.
        fs::create_dir(at("there")).unwrap();
        fs::write(at("there/b.md"), "b").unwrap();
        assert!(copy(&at("folder"), &at("there")).is_err());
        assert_eq!(fs::read(at("there/b.md")).unwrap(), b"b");
        copy(&at("folder"), &at("copy")).unwrap();
        assert_eq!(fs::read(at("copy/inside/a.md")).unwrap(), b"a");
    }

    #[cfg(unix)]
    #[test]
    fn a_link_back_does_not_make_a_copy_endless() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("folder");
        fs::create_dir_all(folder.join("inside")).unwrap();
        fs::write(folder.join("inside/a.md"), "a").unwrap();
        std::os::unix::fs::symlink(&folder, folder.join("inside/back")).unwrap();
        copy(&folder, &dir.path().join("copy")).unwrap();
        assert_eq!(fs::read_dir(dir.path().join("copy/inside")).unwrap().count(), 1);
    }

    #[test]
    fn names_windows_does_not_take() {
        for bad in ["", " ", "a/b", "что?", "con", "NUL.txt", "com1", "a.", "a "] {
            assert!(!is_name(bad), "{bad:?}");
        }
        for good in ["a", ".gitignore", "письмо маме.txt", "console.log", "com10"] {
            assert!(is_name(good), "{good:?}");
        }
    }
}
