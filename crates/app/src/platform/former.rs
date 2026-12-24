//! Until 0.4 the program was called Folio. What it kept is taken over once, on the first start under the new name.

use std::{fs, io, path::Path};

/// Copies the settings, the session, the keys and the drafts of Folio, if there is nothing of Letterpin in `base` yet.
/// The old ones stay where they are.
pub fn take_over(base: &Path) {
    let (old, new) = (base.join("Folio"), base.join("Letterpin"));
    if new.exists() || !old.is_dir() {
        return;
    }
    // All of it or nothing: a copy that breaks off half way does not become the settings.
    let making = base.join(format!("Letterpin.{}", std::process::id()));
    let done = letterpin_core::folder::copy(&old, &making).and_then(|()| fs::rename(&making, &new));
    if let Err(error) = done {
        let _ = fs::remove_dir_all(&making);
        // Somebody else may have been quicker, and that is fine.
        if error.kind() != io::ErrorKind::AlreadyExists && !new.exists() {
            eprintln!("Could not take over the settings of Folio: {error}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_folio_kept_is_taken_over_once() {
        let dir = tempfile::tempdir().unwrap();
        let (old, new) = (dir.path().join("Folio"), dir.path().join("Letterpin"));
        take_over(dir.path());
        assert!(!new.exists(), "there was no Folio");
        fs::create_dir_all(old.join("drafts")).unwrap();
        for (name, text) in [("settings.json", "{}"), ("keys.json", "{1}"), ("drafts/7-1.txt", "черновик")] {
            fs::write(old.join(name), text).unwrap();
        }
        take_over(dir.path());
        assert_eq!(fs::read_to_string(new.join("drafts/7-1.txt")).unwrap(), "черновик");
        assert_eq!(fs::read_to_string(new.join("keys.json")).unwrap(), "{1}");
        assert!(old.join("settings.json").exists() && old.join("drafts/7-1.txt").exists(), "the old ones stay");
        // From now on they go their own ways.
        fs::write(new.join("settings.json"), "new").unwrap();
        fs::write(old.join("settings.json"), "old").unwrap();
        take_over(dir.path());
        assert_eq!(fs::read_to_string(new.join("settings.json")).unwrap(), "new");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 2, "nothing is left beside them");
    }
}
