//! The registry of the person, HKEY_CURRENT_USER, behind a trait. `Hkcu` is the real one, `MemReg` stands for it in tests and
//! in a folder that stands for the computer (`--root`). `Journal` writes down what is changed, so that it can be put back.
//!
//! Paths begin below HKEY_CURRENT_USER: `Software\...`. Names do not care about capitals, as in Windows.

use std::{
    collections::BTreeMap,
    io,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard},
};

use serde::{Deserialize, Serialize};

const REG_SZ: u32 = 1;
const REG_EXPAND_SZ: u32 = 2;
const REG_DWORD: u32 = 4;

/// What a value is. Whatever is neither a text nor a number is kept byte by byte, so that it can be put back as it was.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Value {
    Text(String),
    Number(u32),
    Raw { kind: u32, data: Vec<u8> },
}

impl Value {
    /// A text in which Windows puts something in place of `%NAME%`.
    pub fn expand(text: &str) -> Self {
        Self::Raw { kind: REG_EXPAND_SZ, data: wide(text).iter().flat_map(|unit| unit.to_le_bytes()).collect() }
    }

    /// The text of either kind, as it is written: `%ProgramFiles%` stays.
    pub fn text(&self) -> Option<String> {
        match self {
            Self::Text(text) => Some(text.clone()),
            Self::Raw { kind: REG_EXPAND_SZ, data } => Some(from_wide(data)),
            _ => None,
        }
    }

    /// Another text of the same kind.
    pub fn with_text(&self, text: &str) -> Self {
        match self {
            Self::Text(_) => Self::Text(text.into()),
            _ => Self::expand(text),
        }
    }
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(Some(0)).collect()
}

fn from_wide(bytes: &[u8]) -> String {
    let units = bytes.as_chunks().0.iter().map(|pair| u16::from_le_bytes(*pair));
    String::from_utf16_lossy(&units.take_while(|unit| *unit != 0).collect::<Vec<_>>())
}

/// To delete what is not there is no mistake.
pub trait Reg: Send + Sync {
    fn value(&self, path: &str, name: &str) -> Option<Value>;
    /// Makes the key and those above it, if they are missing.
    fn set_value(&self, path: &str, name: &str, value: &Value) -> io::Result<()>;
    fn delete_value(&self, path: &str, name: &str) -> io::Result<()>;
    fn create_key(&self, path: &str) -> io::Result<()>;
    fn exists(&self, path: &str) -> bool;
    /// The key with everything in it.
    fn delete_tree(&self, path: &str) -> io::Result<()>;
    fn names(&self, path: &str) -> Vec<String>;
    fn subkeys(&self, path: &str) -> Vec<String>;
    /// Whatever is only remembered so far is written down.
    fn flush(&self) -> io::Result<()> {
        Ok(())
    }

    fn text(&self, path: &str, name: &str) -> Option<String> {
        self.value(path, name)?.text()
    }

    fn set(&self, path: &str, name: &str, text: &str) -> io::Result<()> {
        self.set_value(path, name, &Value::Text(text.into()))
    }

    fn number(&self, path: &str, name: &str) -> Option<u32> {
        match self.value(path, name) {
            Some(Value::Number(number)) => Some(number),
            _ => None,
        }
    }

    fn set_number(&self, path: &str, name: &str, number: u32) -> io::Result<()> {
        self.set_value(path, name, &Value::Number(number))
    }

    fn delete_if_empty(&self, path: &str) -> io::Result<()> {
        if self.exists(path) && self.names(path).is_empty() && self.subkeys(path).is_empty() {
            self.delete_tree(path)?;
        }
        Ok(())
    }
}

/// Where in the registry everything goes. That is `Software`, or another key for a rehearsal.
#[derive(Clone)]
pub struct Root {
    base: String,
    reg: Arc<dyn Reg>,
}

const SOFTWARE: &str = "Software";

impl Root {
    pub fn new(base: Option<&str>, reg: Arc<dyn Reg>) -> Self {
        Self { base: base.unwrap_or(SOFTWARE).trim_matches('\\').into(), reg }
    }

    pub fn reg(&self) -> &dyn Reg {
        &*self.reg
    }

    pub fn base(&self) -> &str {
        &self.base
    }

    pub fn at(&self, path: &str) -> String {
        format!("{}\\{path}", self.base)
    }

    pub fn classes(&self, path: &str) -> String {
        self.at(&format!("Classes\\{path}"))
    }

    /// The variables of the person. They do not lie under `Software`.
    pub fn environment(&self) -> String {
        if self.base == SOFTWARE { "Environment".into() } else { self.at("Environment") }
    }
}

// ---- to put back what was there

/// A key with everything in it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Tree {
    values: Vec<(String, Value)>,
    subkeys: Vec<(String, Tree)>,
}

fn read_tree(reg: &dyn Reg, path: &str) -> Tree {
    let values = reg.names(path).into_iter().filter_map(|name| reg.value(path, &name).map(|value| (name, value)));
    let mut values: Vec<_> = values.collect();
    // Windows lists them as they came.
    values.sort_by(|(a, _), (b, _)| a.cmp(b));
    let subkeys = reg.subkeys(path).into_iter().map(|name| {
        let tree = read_tree(reg, &format!("{path}\\{name}"));
        (name, tree)
    });
    Tree { values, subkeys: subkeys.collect() }
}

fn write_tree(reg: &dyn Reg, path: &str, tree: &Tree) -> io::Result<()> {
    reg.create_key(path)?;
    for (name, value) in &tree.values {
        reg.set_value(path, name, value)?;
    }
    tree.subkeys.iter().try_for_each(|(name, tree)| write_tree(reg, &format!("{path}\\{name}"), tree))
}

enum Change {
    /// A key that was not there.
    Made(String),
    Value {
        path: String,
        name: String,
        was: Option<Value>,
    },
    Deleted {
        path: String,
        was: Tree,
    },
}

/// A registry that remembers how it was before.
pub struct Journal<'a> {
    reg: &'a dyn Reg,
    changes: Mutex<Vec<Change>>,
}

impl<'a> Journal<'a> {
    pub fn new(reg: &'a dyn Reg) -> Self {
        Self { reg, changes: Mutex::default() }
    }

    fn note(&self, change: Change) {
        self.changes.lock().unwrap_or_else(|e| e.into_inner()).push(change);
    }

    /// Before a key is written into: which of those that lead to it will be the first new one.
    fn note_missing(&self, path: &str) -> bool {
        if self.reg.exists(path) {
            return false;
        }
        let ends = path.match_indices('\\').map(|(at, _)| at).chain(Some(path.len()));
        if let Some(first) = ends.map(|end| &path[..end]).find(|key| !self.reg.exists(key)) {
            self.note(Change::Made(first.into()));
        }
        true
    }

    /// Puts everything back, the last change first. What cannot be put back does not stop the rest.
    pub fn undo(&self) -> io::Result<()> {
        let changes = std::mem::take(&mut *self.changes.lock().unwrap_or_else(|e| e.into_inner()));
        let mut result = Ok(());
        for change in changes.into_iter().rev() {
            let done = match &change {
                Change::Made(path) => self.reg.delete_tree(path),
                Change::Value { path, name, was: Some(value) } => self.reg.set_value(path, name, value),
                Change::Value { path, name, was: None } => self.reg.delete_value(path, name),
                Change::Deleted { path, was } => write_tree(self.reg, path, was),
            };
            result = result.and(done);
        }
        result.and(self.reg.flush())
    }
}

impl Reg for Journal<'_> {
    fn value(&self, path: &str, name: &str) -> Option<Value> {
        self.reg.value(path, name)
    }
    fn set_value(&self, path: &str, name: &str, value: &Value) -> io::Result<()> {
        if !self.note_missing(path) {
            let was = self.reg.value(path, name);
            if was.as_ref() == Some(value) {
                return Ok(());
            }
            self.note(Change::Value { path: path.into(), name: name.into(), was });
        }
        self.reg.set_value(path, name, value)
    }
    fn delete_value(&self, path: &str, name: &str) -> io::Result<()> {
        if let Some(was) = self.reg.value(path, name) {
            self.note(Change::Value { path: path.into(), name: name.into(), was: Some(was) });
        }
        self.reg.delete_value(path, name)
    }
    fn create_key(&self, path: &str) -> io::Result<()> {
        self.note_missing(path);
        self.reg.create_key(path)
    }
    fn exists(&self, path: &str) -> bool {
        self.reg.exists(path)
    }
    fn delete_tree(&self, path: &str) -> io::Result<()> {
        if self.reg.exists(path) {
            self.note(Change::Deleted { path: path.into(), was: read_tree(self.reg, path) });
        }
        self.reg.delete_tree(path)
    }
    fn names(&self, path: &str) -> Vec<String> {
        self.reg.names(path)
    }
    fn subkeys(&self, path: &str) -> Vec<String> {
        self.reg.subkeys(path)
    }
    fn flush(&self) -> io::Result<()> {
        self.reg.flush()
    }
}

// ---- the real one

pub struct Hkcu;

mod hkcu {
    use std::{io, ptr};

    use windows_sys::Win32::{
        Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS},
        System::Registry::{
            HKEY, HKEY_CURRENT_USER, KEY_READ, KEY_WRITE, REG_OPTION_NON_VOLATILE, RRF_NOEXPAND, RRF_RT_ANY,
            RegCloseKey, RegCreateKeyExW, RegDeleteKeyValueW, RegDeleteTreeW, RegEnumKeyExW, RegEnumValueW,
            RegGetValueW, RegOpenKeyExW, RegSetValueExW,
        },
    };

    use super::{REG_DWORD, REG_SZ, Value, from_wide, wide};

    fn check(status: u32) -> io::Result<()> {
        if status == ERROR_SUCCESS { Ok(()) } else { Err(io::Error::from_raw_os_error(status as i32)) }
    }

    /// What is not there need not be deleted.
    fn gone(status: u32) -> io::Result<()> {
        if status == ERROR_FILE_NOT_FOUND { Ok(()) } else { check(status) }
    }

    struct Key(HKEY);

    impl Drop for Key {
        fn drop(&mut self) {
            unsafe { RegCloseKey(self.0) };
        }
    }

    fn open(path: &str) -> io::Result<Key> {
        let mut key = ptr::null_mut();
        check(unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, wide(path).as_ptr(), 0, KEY_READ, &mut key) })?;
        Ok(Key(key))
    }

    pub fn create(path: &str) -> io::Result<()> {
        make(path).map(drop)
    }

    fn make(path: &str) -> io::Result<Key> {
        let (path, mut key) = (wide(path), ptr::null_mut());
        check(unsafe {
            RegCreateKeyExW(
                HKEY_CURRENT_USER,
                path.as_ptr(),
                0,
                ptr::null(),
                REG_OPTION_NON_VOLATILE,
                KEY_WRITE,
                ptr::null(),
                &mut key,
                ptr::null_mut(),
            )
        })?;
        Ok(Key(key))
    }

    pub fn value(path: &str, name: &str) -> Option<Value> {
        let (path, name) = (wide(path), wide(name));
        let (mut kind, mut length) = (0, 0);
        let get = |kind: &mut u32, data: *mut u8, length: &mut u32| unsafe {
            let how = RRF_RT_ANY | RRF_NOEXPAND;
            RegGetValueW(HKEY_CURRENT_USER, path.as_ptr(), name.as_ptr(), how, kind, data.cast(), length)
        };
        if get(&mut kind, ptr::null_mut(), &mut length) != ERROR_SUCCESS {
            return None;
        }
        // It may have grown in between.
        let mut data = vec![0u8; length as usize + 64];
        length = data.len() as u32;
        if get(&mut kind, data.as_mut_ptr(), &mut length) != ERROR_SUCCESS {
            return None;
        }
        data.truncate(length as usize);
        Some(match (kind, data.as_slice()) {
            (REG_SZ, text) => Value::Text(from_wide(text)),
            (REG_DWORD, &[a, b, c, d]) => Value::Number(u32::from_le_bytes([a, b, c, d])),
            _ => Value::Raw { kind, data },
        })
    }

    pub fn set_value(path: &str, name: &str, value: &Value) -> io::Result<()> {
        let (kind, data) = match value {
            Value::Text(text) => (REG_SZ, wide(text).iter().flat_map(|unit| unit.to_le_bytes()).collect()),
            Value::Number(number) => (REG_DWORD, number.to_le_bytes().to_vec()),
            Value::Raw { kind, data } => (*kind, data.clone()),
        };
        let key = make(path)?;
        check(unsafe { RegSetValueExW(key.0, wide(name).as_ptr(), 0, kind, data.as_ptr(), data.len() as u32) })
    }

    pub fn delete_value(path: &str, name: &str) -> io::Result<()> {
        gone(unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, wide(path).as_ptr(), wide(name).as_ptr()) })
    }

    pub fn exists(path: &str) -> bool {
        open(path).is_ok()
    }

    /// With a name of a key this takes the key itself too.
    pub fn delete_tree(path: &str) -> io::Result<()> {
        gone(unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, wide(path).as_ptr()) })
    }

    /// The names of the values, or those of the keys in it.
    pub fn names(path: &str, values: bool) -> Vec<String> {
        let Ok(key) = open(path) else { return Vec::new() };
        let none = ptr::null_mut;
        let mut all = Vec::new();
        // No name is longer.
        let mut name = vec![0u16; 16_384];
        for at in 0.. {
            let mut length = name.len() as u32;
            let status = unsafe {
                if values {
                    RegEnumValueW(
                        key.0,
                        at,
                        name.as_mut_ptr(),
                        &mut length,
                        ptr::null(),
                        none(),
                        ptr::null_mut(),
                        none(),
                    )
                } else {
                    let (class, time) = (ptr::null_mut(), ptr::null_mut());
                    RegEnumKeyExW(key.0, at, name.as_mut_ptr(), &mut length, ptr::null(), class, none(), time)
                }
            };
            if status != ERROR_SUCCESS {
                break;
            }
            all.push(String::from_utf16_lossy(&name[..length as usize]));
        }
        all
    }
}

impl Reg for Hkcu {
    fn value(&self, path: &str, name: &str) -> Option<Value> {
        hkcu::value(path, name)
    }
    fn set_value(&self, path: &str, name: &str, value: &Value) -> io::Result<()> {
        hkcu::set_value(path, name, value)
    }
    fn delete_value(&self, path: &str, name: &str) -> io::Result<()> {
        hkcu::delete_value(path, name)
    }
    fn create_key(&self, path: &str) -> io::Result<()> {
        hkcu::create(path)
    }
    fn exists(&self, path: &str) -> bool {
        hkcu::exists(path)
    }
    fn delete_tree(&self, path: &str) -> io::Result<()> {
        hkcu::delete_tree(path)
    }
    fn names(&self, path: &str) -> Vec<String> {
        hkcu::names(path, true)
    }
    fn subkeys(&self, path: &str) -> Vec<String> {
        hkcu::names(path, false)
    }
}

// ---- one in memory

#[derive(Clone, Default)]
struct MemKey {
    /// As it was written first. The map knows it in small letters.
    path: String,
    values: BTreeMap<String, (String, Value)>,
}

#[derive(Default)]
struct MemState {
    keys: BTreeMap<String, MemKey>,
    /// Nobody can write there: for tests of what is left after a failure.
    closed: Option<String>,
    changed: bool,
}

/// What is in the registry: the paths of the keys, and the values of each.
pub type Dump = BTreeMap<String, BTreeMap<String, Value>>;

/// A registry in memory. One that has a file goes on from there at the next start.
#[derive(Default)]
pub struct MemReg {
    state: Mutex<MemState>,
    file: Option<PathBuf>,
}

fn small(path: &str) -> String {
    path.trim_matches('\\').to_lowercase()
}

impl MemReg {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn in_file(file: &Path) -> io::Result<Self> {
        let this = Self { file: Some(file.into()), ..Self::default() };
        if file.exists() {
            let saved: Dump = serde_json::from_slice(&std::fs::read(file)?)?;
            let mut state = this.lock();
            for (path, values) in saved {
                let values = values.into_iter().map(|(name, value)| (name.to_lowercase(), (name, value))).collect();
                state.keys.insert(small(&path), MemKey { path, values });
            }
        }
        Ok(this)
    }

    /// From now on nothing can be written there. Without a path everything can be written again.
    pub fn close(&self, path: Option<&str>) {
        self.lock().closed = path.map(small);
    }

    pub fn dump(&self) -> Dump {
        let values = |key: &MemKey| key.values.values().cloned().collect();
        self.lock().keys.values().map(|key| (key.path.clone(), values(key))).collect()
    }

    fn lock(&self) -> MutexGuard<'_, MemState> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn change(&self, path: &str, act: impl FnOnce(&mut MemState)) -> io::Result<()> {
        let mut state = self.lock();
        let path = small(path);
        let shut = |closed: &String| path == *closed || path.starts_with(&format!("{closed}\\"));
        if state.closed.as_ref().is_some_and(shut) {
            return Err(io::Error::from_raw_os_error(5));
        }
        act(&mut state);
        state.changed = true;
        Ok(())
    }
}

impl MemState {
    fn make(&mut self, path: &str) {
        let path = path.trim_matches('\\');
        for end in path.match_indices('\\').map(|(at, _)| at).chain(Some(path.len())) {
            let key = &path[..end];
            let new = || MemKey { path: key.into(), ..MemKey::default() };
            self.keys.entry(key.to_lowercase()).or_insert_with(new);
        }
    }
}

impl Reg for MemReg {
    fn value(&self, path: &str, name: &str) -> Option<Value> {
        self.lock().keys.get(&small(path))?.values.get(&name.to_lowercase()).map(|(_, value)| value.clone())
    }
    fn set_value(&self, path: &str, name: &str, value: &Value) -> io::Result<()> {
        self.change(path, |state| {
            state.make(path);
            if let Some(key) = state.keys.get_mut(&small(path)) {
                key.values.insert(name.to_lowercase(), (name.into(), value.clone()));
            }
        })
    }
    fn delete_value(&self, path: &str, name: &str) -> io::Result<()> {
        if self.value(path, name).is_none() {
            return Ok(());
        }
        self.change(path, |state| {
            if let Some(key) = state.keys.get_mut(&small(path)) {
                key.values.remove(&name.to_lowercase());
            }
        })
    }
    fn create_key(&self, path: &str) -> io::Result<()> {
        self.change(path, |state| state.make(path))
    }
    fn exists(&self, path: &str) -> bool {
        self.lock().keys.contains_key(&small(path))
    }
    fn delete_tree(&self, path: &str) -> io::Result<()> {
        if !self.exists(path) {
            return Ok(());
        }
        let (key, below) = (small(path), format!("{}\\", small(path)));
        self.change(path, |state| state.keys.retain(|other, _| *other != key && !other.starts_with(&below)))
    }
    fn names(&self, path: &str) -> Vec<String> {
        let names = |key: &MemKey| key.values.values().map(|(name, _)| name.clone()).collect();
        self.lock().keys.get(&small(path)).map(names).unwrap_or_default()
    }
    fn subkeys(&self, path: &str) -> Vec<String> {
        let above = format!("{}\\", small(path));
        let last = |path: &str| path.rsplit('\\').next().unwrap_or_default().to_string();
        let state = self.lock();
        let inside = state.keys.iter().filter(|(key, _)| key.strip_prefix(&above).is_some_and(|k| !k.contains('\\')));
        inside.map(|(_, key)| last(&key.path)).collect()
    }
    fn flush(&self) -> io::Result<()> {
        let changed = std::mem::take(&mut self.lock().changed);
        match &self.file {
            Some(file) if changed => std::fs::write(file, serde_json::to_vec_pretty(&self.dump())?),
            _ => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Everything the installer asks of a registry, on the real one and on the one in memory.
    fn serves(reg: &dyn Reg, base: &str) {
        let key = format!("{base}\\Classes\\.md");
        reg.set(&key, "", "another.editor").unwrap();
        reg.set(&key, "Content Type", "").unwrap();
        reg.set_number(&key, "Flags", 2).unwrap();
        reg.set_value(&key, "Bytes", &Value::Raw { kind: 3, data: vec![1, 2, 3] }).unwrap();
        reg.set_value(&key, "Path", &Value::expand("%HOME%\\тексты")).unwrap();
        reg.create_key(&format!("{key}\\Empty")).unwrap();
        assert_eq!(reg.text(&key, "PATH").as_deref(), Some("%HOME%\\тексты"));
        assert_eq!(reg.text(&key, "").as_deref(), Some("another.editor"));
        assert_eq!((reg.number(&key, "flags"), reg.number(&key, "")), (Some(2), None));
        assert_eq!(reg.subkeys(&key), ["Empty"]);
        assert_eq!(reg.names(&key).len(), 5);
        let before = read_tree(reg, base);

        let journal = Journal::new(reg);
        journal.set(&key, "", "BoltText.md").unwrap();
        journal.set(&key, "New", "").unwrap();
        journal.delete_value(&key, "").unwrap();
        assert_eq!(reg.value(&key, ""), None);
        journal.delete_value(&key, "Bytes").unwrap();
        journal.delete_value(&key, "Path").unwrap();
        journal.set(&format!("{base}\\Classes\\BoltText.md\\shell\\open\\command"), "", "\"x\" \"%1\"").unwrap();
        journal.set(&format!("{base}\\Classes\\BoltText.md"), "", "Markdown").unwrap();
        journal.delete_if_empty(&format!("{key}\\Empty")).unwrap();
        assert!(!reg.exists(&format!("{key}\\Empty")));
        assert_ne!(read_tree(reg, base), before);
        journal.undo().unwrap();
        assert_eq!(read_tree(reg, base), before);

        let journal = Journal::new(reg);
        journal.delete_tree(&key).unwrap();
        journal.set(&key, "", "BoltText.md").unwrap();
        assert_eq!(reg.names(&key).len(), 1);
        journal.undo().unwrap();
        assert_eq!(read_tree(reg, base), before);

        // What is not there is no trouble.
        reg.delete_value(&key, "nothing").unwrap();
        reg.delete_tree(&format!("{base}\\Nothing")).unwrap();
        assert!(!reg.exists(&format!("{base}\\Nothing")) && reg.names(&format!("{base}\\Nothing")).is_empty());
        reg.delete_tree(base).unwrap();
        assert!(!reg.exists(base));
    }

    #[test]
    fn the_one_in_memory_serves() {
        serves(&MemReg::new(), "Software\\T");
    }

    #[test]
    fn the_real_one_serves() {
        // However it ends, nothing of it stays in there.
        struct Scratch(String);
        impl Drop for Scratch {
            fn drop(&mut self) {
                let _ = Hkcu.delete_tree(&self.0);
            }
        }
        let scratch = Scratch(format!("Software\\BoltTextSetupTest{}", std::process::id()));
        serves(&Hkcu, &scratch.0);
    }

    #[test]
    fn a_key_that_is_closed_refuses() {
        let reg = MemReg::new();
        reg.close(Some("Software\\Closed"));
        assert!(reg.set("Software\\Closed\\X", "", "").is_err());
        assert!(reg.set("Software\\Open", "", "").is_ok());
        reg.close(None);
        assert!(reg.set("Software\\Closed\\X", "", "").is_ok());
    }

    #[test]
    fn one_with_a_file_goes_on_from_there() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("registry.json");
        let reg = MemReg::in_file(&file).unwrap();
        reg.set("Software\\BoltText", "Name", "1").unwrap();
        reg.set_number("Software\\BoltText", "Number", 7).unwrap();
        assert!(!file.exists());
        reg.flush().unwrap();
        let again = MemReg::in_file(&file).unwrap();
        assert_eq!(again.text("software\\bolttext", "name").as_deref(), Some("1"));
        assert_eq!(again.dump(), reg.dump());
    }
}
