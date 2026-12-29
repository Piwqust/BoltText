//! Puts the files of BoltText behind a finished `bolttext-setup.exe`. `packaging/windows/build.ps1` calls it.
//!
//! ```text
//! bolttext-pack --setup <bolttext-setup.exe> --out <the finished one> --version 0.6.0 [--level 19] <files>
//! ```
//!
//! Every file goes in under its own name.

#[cfg(windows)]
fn main() {
    if let Err(error) = pack(std::env::args_os().skip(1)) {
        eprintln!("bolttext-pack: {error}");
        std::process::exit(1);
    }
}

#[cfg(not(windows))]
fn main() {}

#[cfg(windows)]
fn pack(mut words: impl Iterator<Item = std::ffi::OsString>) -> Result<(), Box<dyn std::error::Error>> {
    use std::path::{Path, PathBuf};

    use bolttext_setup::payload::{Payload, pack};

    let (mut setup, mut out, mut version, mut level, mut files) = (None, None, None, 19, Vec::new());
    while let Some(word) = words.next() {
        let mut next = || words.next().ok_or(format!("{} wants something after it", word.display()));
        match word.to_str() {
            Some("--setup") => setup = Some(PathBuf::from(next()?)),
            Some("--out") => out = Some(PathBuf::from(next()?)),
            Some("--version") => version = Some(next()?.to_string_lossy().into_owned()),
            Some("--level") => level = next()?.to_string_lossy().parse()?,
            _ => files.push(PathBuf::from(word)),
        }
    }
    let (setup, out) = (setup.ok_or("--setup is missing")?, out.ok_or("--out is missing")?);
    let name = |file: &Path| file.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let files: Vec<_> = files.into_iter().map(|file| (name(&file), file)).collect();
    pack(&setup, &files, &version.ok_or("--version is missing")?, &out, level)?;
    let payload = Payload::open(&out)?.ok_or("nothing is behind it")?;
    payload.verify(&mut |_, _| {})?;
    let mega = |bytes: u64| bytes as f64 / 1_048_576.0;
    let (all, whole) = (mega(payload.manifest.total()), mega(std::fs::metadata(&out)?.len()));
    println!("{}  {whole:.1} MB, with {} files of {all:.1} MB", out.display(), files.len());
    Ok(())
}
