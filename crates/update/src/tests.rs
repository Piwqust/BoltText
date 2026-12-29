//! The way of an update, with a server on this computer and a program that stands anywhere.

use super::*;
use crate::{
    fetch::tests::{Pages, serve},
    manifest::{Manifest, tests as signed},
};

struct Lab {
    dir: tempfile::TempDir,
    updates: Updates,
    pages: Pages,
}

const LATEST: &str = "/releases/latest/download/bolttext-update.json";

/// A copy of version 0.6.0 that is installed, as far as anybody can tell.
fn lab() -> Lab {
    let dir = tempfile::tempdir().unwrap();
    let (base, pages) = serve();
    let source =
        Source { base, keys: vec![signed::keys(7).1], current: "0.6.0".into(), system: "windows-x64", of: (0, 0) };
    let place = Place::Installed { root: None };
    Lab { updates: Updates { source, folder: dir.path().join("updates"), place }, dir, pages }
}

fn page(version: &str) -> String {
    format!("/releases/download/v{version}/bolttext-setup.exe")
}

impl Lab {
    /// Puts a release on the server: what is signed, and what lies there.
    fn release(&self, version: &str, signed_file: &[u8], file: &[u8]) {
        let mut manifest: Manifest = signed::of(version);
        let pack = manifest.files.get_mut("windows-x64").unwrap();
        (pack.size, pack.sha256) = (signed_file.len() as u64, hex(&Sha256::digest(signed_file)));
        let raw = signed::seal(&manifest, &signed::keys(7).0);
        self.pages.lock().unwrap().extend([(LATEST.into(), raw), (page(version), file.to_vec())]);
    }

    fn files(&self) -> Vec<String> {
        let all = fs::read_dir(self.dir.path().join("updates")).into_iter().flatten().flatten();
        let mut names: Vec<_> = all.map(|file| file.file_name().to_string_lossy().into_owned()).collect();
        names.sort();
        names
    }
}

#[test]
fn a_newer_version_is_found_fetched_and_kept() {
    let lab = lab();
    let new = b"the installer of 0.7.0".repeat(9000);
    lab.release("0.7.0", &new, &new);
    assert!(lab.updates.is_due());
    let found = lab.updates.look().unwrap().expect("0.7.0 is newer");
    assert_eq!((found.version.as_str(), found.size()), ("0.7.0", new.len() as u64));
    assert!(found.page().ends_with("/BoltText/releases/tag/v0.7.0"));
    assert!(!lab.updates.is_due(), "not again at once");
    assert_eq!(lab.updates.begin(), Begun::default(), "it is not here yet");
    let mut told = Vec::new();
    lab.updates
        .fetch(&found, &mut |part| {
            told.push(part);
            true
        })
        .unwrap();
    assert!(told.is_sorted() && told.last() == Some(&1.0), "{told:?}");
    assert_eq!(lab.files(), ["0.7.0-bolttext-setup.exe", "bolttext-update.json", "state.json"]);
    assert!(fs::read(lab.updates.folder.join("0.7.0-bolttext-setup.exe")).unwrap() == new);
    // The next start finds it without asking anybody, and does not fetch it twice.
    lab.pages.lock().unwrap().clear();
    let begun = lab.updates.begin();
    assert_eq!(begun, Begun { fault: None, ready: Some(found.clone()) });
    lab.updates.fetch(&found, &mut |_| true).unwrap();
    // Somebody has changed it: it goes.
    fs::write(lab.updates.folder.join("0.7.0-bolttext-setup.exe"), "something else").unwrap();
    assert!(matches!(lab.updates.install(&found, &[]), Err(Fault::Untrusted(_))));
    assert_eq!((lab.updates.begin(), lab.files()), (Begun::default(), vec!["state.json".to_string()]));
    // An installer that could not be taken away at once goes a little later; one that waits stays.
    fs::write(lab.updates.folder.join("0.6.0-bolttext-setup.exe"), "left").unwrap();
    lab.updates.tidy();
    assert_eq!(lab.files(), ["state.json"]);
}

#[test]
fn what_is_not_newer_is_no_news() {
    let lab = lab();
    for version in ["0.6.0", "0.5.9"] {
        lab.release(version, b"x", b"x");
        assert_eq!(lab.updates.look(), Ok(None), "{version}");
    }
    // A release without a file for this computer.
    lab.release("0.7.0", b"x", b"x");
    let updates = Updates {
        source: Source {
            system: "haiku",
            keys: lab.updates.source.keys.clone(),
            base: lab.updates.source.base.clone(),
            current: "0.6.0".into(),
            of: (0, 0),
        },
        folder: lab.dir.path().join("other"),
        place: Place::Loose,
    };
    assert_eq!(updates.look(), Ok(None));
}

#[test]
fn what_was_not_signed_is_not_kept() {
    let lab = lab();
    // The file is another one, longer, or shorter.
    for wrong in [&b"another installer"[..], b"the real installer, and more", b"the real"] {
        lab.release("0.7.0", b"the real installer", wrong);
        let found = lab.updates.look().unwrap().unwrap();
        let got = lab.updates.fetch(&found, &mut |_| true);
        assert!(matches!(got, Err(Fault::Untrusted(_))), "{got:?}");
        assert_eq!(lab.files().iter().filter(|name| name.contains("setup") && !name.ends_with(".part")).count(), 0);
        assert_eq!(lab.updates.begin().ready, None);
    }
    // Signed by somebody else.
    let raw = signed::seal(&signed::of("0.9.0"), &signed::keys(8).0);
    lab.pages.lock().unwrap().insert(LATEST.into(), raw);
    assert!(matches!(lab.updates.look(), Err(Fault::Untrusted(_))));
    lab.pages.lock().unwrap().insert(LATEST.into(), vec![b' '; LONGEST + 9]);
    assert!(matches!(lab.updates.look(), Err(Fault::Untrusted(_))));
}

#[test]
fn without_an_answer_it_asks_again_in_an_hour() {
    let lab = lab();
    assert!(matches!(lab.updates.look(), Err(Fault::Offline(_))), "there is no release");
    assert!(!lab.updates.is_due());
    let at = |looked: Option<u64>, failed: Option<u64>| {
        lab.updates.remember(|memo| (memo.looked, memo.failed) = (looked, failed));
        lab.updates.is_due()
    };
    assert!(at(None, Some(now() - 3700)) && !at(None, Some(now() - 3000)));
    assert!(at(Some(now() - 13 * 3600), None) && !at(Some(now() - 11 * 3600), None));
    assert!(at(Some(now() + 9 * 3600), None), "the clock was set back");
    // Somebody has had enough of it in the middle.
    let new = vec![5; 400_000];
    lab.release("0.7.0", &new, &new);
    let found = lab.updates.look().unwrap().unwrap();
    assert_eq!(lab.updates.fetch(&found, &mut |_| false), Err(Fault::Stopped));
    assert_eq!(lab.updates.begin().ready, None);
}

/// The next start knows what became of the attempt.
#[test]
fn the_next_start_sees_what_became_of_it() {
    let lab = lab();
    let tried = |to: &str, at: u64, result: Option<&str>| {
        lab.updates.remember(|memo| memo.pending = Some(Pending { to: to.into(), at }));
        if let Some(result) = result {
            fs::write(lab.updates.folder.join("result"), result).unwrap();
        }
        let begun = lab.updates.begin();
        assert!(!lab.updates.folder.join("result").exists(), "whoever waits for this start sees it");
        (begun.fault, lab.updates.memo().pending.is_some())
    };
    assert_eq!(tried("0.6.0", now(), Some("0")), (None, false), "this is the new one");
    assert_eq!(tried("0.6.0", now(), None), (None, false));
    assert_eq!(tried("0.7.0", now(), Some("8")), (Some(Fault::Install(Some(8))), false));
    assert_eq!(tried("0.7.0", now(), Some("20")), (Some(Fault::NotAllowed), false));
    assert_eq!(tried("0.7.0", now(), None), (None, true), "the installer may still be at work");
    assert_eq!(tried("0.7.0", now() - PATIENCE - 1, None), (Some(Fault::Install(None)), false));
}

#[test]
fn only_the_helper_is_a_helper() {
    let words = |words: &[&str]| words.iter().map(std::ffi::OsString::from).collect::<Vec<_>>();
    assert_eq!(helper(words(&[])), None);
    assert_eq!(helper(words(&["notes.md", HELPER])), None);
    assert_eq!(helper(words(&[HELPER, "/nowhere/job.json"])), Some(2));
}

#[test]
fn a_version_for_people_trusts_no_key_of_a_check() {
    assert!(CHECK_KEY.is_none() && FOR_CHECKS.is_none());
    assert_eq!(VERSION, env!("CARGO_PKG_VERSION"));
}
