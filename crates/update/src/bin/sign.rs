//! What the release workflow needs for the signed file, see docs/RELEASING.md. The signature itself is made by openssl, in a job
//! that runs nothing of ours.
//!
//! ```text
//! bolttext-sign manifest <folder> <version> <out>    what is to be signed: every file of the release that is there
//! bolttext-sign check <bolttext-update.json> <folder>    with the keys of the program, and with the files themselves
//! ```
//! `--without windows-arm64` after the folder: that file may be missing.

use std::{
    collections::BTreeMap,
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};

use anyhow::{Context as _, bail, ensure};
use bolttext_update::{
    manifest::{Manifest, PUBLIC_KEYS, Pack, SYSTEMS},
    measure,
};

fn packs(folder: &Path, without: &[&str]) -> anyhow::Result<BTreeMap<String, Pack>> {
    let mut packs = BTreeMap::new();
    for (system, file, needs) in SYSTEMS {
        let path = folder.join(file);
        if !path.is_file() && without.contains(&system) {
            println!("{system}: left out");
            continue;
        }
        let (size, sha256) = measure(&path).with_context(|| format!("{}", path.display()))?;
        println!("{system}: {file}, {size} bytes, {sha256}");
        packs.insert(system.into(), Pack { file: file.into(), size, sha256, needs: needs.map(Into::into) });
    }
    Ok(packs)
}

fn main() -> anyhow::Result<()> {
    let words: Vec<String> = std::env::args().skip(1).collect();
    let (mut plain, mut without) = (Vec::new(), Vec::new());
    let mut words = words.iter().map(String::as_str);
    while let Some(word) = words.next() {
        match word {
            "--without" => without.push(words.next().context("--without what?")?),
            _ => plain.push(word),
        }
    }
    match plain[..] {
        ["manifest", folder, version, out] => {
            let now = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs();
            let manifest = Manifest::new(version, now, packs(Path::new(folder), &without)?);
            std::fs::write(out, manifest.text()?)?;
        }
        ["check", file, folder] => {
            let manifest = Manifest::open(&std::fs::read(file)?, PUBLIC_KEYS)?;
            ensure!(manifest.files == packs(Path::new(folder), &without)?, "the files are not those that were signed");
            println!("BoltText {}: signed with the key of the program", manifest.version);
        }
        _ => bail!("bolttext-sign manifest <folder> <version> <out> | check <file> <folder>"),
    }
    Ok(())
}
