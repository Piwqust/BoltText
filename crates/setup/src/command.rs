//! The command `bolttext` in a terminal: the folder of the program stands in the `Path` of the person.

use std::{io, path::Path};

use crate::reg::{Reg, Root, Value};

const PATH: &str = "Path";

/// Whether this part of a path is the folder.
fn is_folder(part: &str, folder: &Path) -> bool {
    let trim = |text: &str| text.trim().trim_matches('"').trim_end_matches('\\').to_lowercase();
    trim(part) == trim(&folder.to_string_lossy())
}

pub fn is_there(root: &Root, folder: &Path) -> bool {
    let path = root.reg().text(&root.environment(), PATH).unwrap_or_default();
    path.split(';').any(|part| is_folder(part, folder))
}

/// Puts the folder at the end of the path, or takes it out. The rest stays letter by letter. True: something has changed.
pub fn put(root: &Root, reg: &dyn Reg, folder: &Path, wanted: bool) -> io::Result<bool> {
    let key = root.environment();
    let now = reg.value(&key, PATH);
    let Some(path) = now.as_ref().map_or(Some(String::new()), Value::text) else {
        // Neither of the two kinds a path can be. It is not ours to mend.
        return Ok(false);
    };
    if path.split(';').any(|part| is_folder(part, folder)) == wanted {
        return Ok(false);
    }
    let new = if wanted {
        let between = if path.is_empty() || path.ends_with(';') { "" } else { ";" };
        format!("{path}{between}{}", folder.display())
    } else {
        path.split(';').filter(|part| !is_folder(part, folder)).collect::<Vec<_>>().join(";")
    };
    match now {
        _ if new.is_empty() => reg.delete_value(&key, PATH)?,
        Some(now) => reg.set_value(&key, PATH, &now.with_text(&new))?,
        None => reg.set_value(&key, PATH, &Value::expand(&new))?,
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::reg::MemReg;

    #[test]
    fn the_path_gets_the_folder_and_loses_it_again() {
        let folder = Path::new("C:\\Users\\я\\Programs\\BoltText");
        for first in [
            None,
            Some(Value::expand("%USERPROFILE%\\bin;C:\\tools")),
            Some(Value::Text("C:\\tools".into())),
            Some(Value::expand("C:\\a;;\"C:\\b c\"")),
        ] {
            let root = Root::new(None, Arc::new(MemReg::new()));
            let reg = root.reg();
            if let Some(first) = &first {
                reg.set_value("Environment", PATH, first).unwrap();
            }
            assert!(!is_there(&root, folder));
            assert!(!put(&root, reg, folder, false).unwrap(), "it is not in there");
            assert!(put(&root, reg, folder, true).unwrap());
            assert!(!put(&root, reg, folder, true).unwrap(), "once is enough");
            assert!(is_there(&root, folder));
            let now = reg.value("Environment", PATH).unwrap();
            assert!(now.text().unwrap().ends_with("C:\\Users\\я\\Programs\\BoltText"));
            assert!(matches!((&now, &first), (Value::Text(_), Some(Value::Text(_))) | (Value::Raw { .. }, _)));
            assert!(put(&root, reg, folder, false).unwrap());
            assert_eq!(reg.value("Environment", PATH), first);
        }
    }

    #[test]
    fn the_folder_is_known_however_it_is_written() {
        let root = Root::new(None, Arc::new(MemReg::new()));
        let folder = Path::new("C:\\P\\BoltText");
        root.reg().set("Environment", PATH, "C:\\a;c:\\p\\bolttext\\;C:\\P\\BoltText2;").unwrap();
        assert!(is_there(&root, folder));
        put(&root, root.reg(), folder, false).unwrap();
        assert_eq!(root.reg().text("Environment", PATH).as_deref(), Some("C:\\a;C:\\P\\BoltText2;"));
    }

    #[test]
    fn a_rehearsal_has_a_path_of_its_own() {
        let root = Root::new(Some("Software\\Rehearsal"), Arc::new(MemReg::new()));
        put(&root, root.reg(), Path::new("C:\\P"), true).unwrap();
        assert!(root.reg().exists("Software\\Rehearsal\\Environment") && !root.reg().exists("Environment"));
    }
}
