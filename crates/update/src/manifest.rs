//! `bolttext-update.json`, which every release carries beside its files: which version it is, and the size and the SHA-256 of the
//! file for each system, signed with Ed25519. `bolttext-sign` writes it where the release is made, the program reads it, and
//! both do it here.
//!
//! The signature is what makes an update trusted, not the address it comes from: whoever can put a file on the page of a release
//! still cannot make BoltText run it without the private key.

use std::collections::BTreeMap;

use anyhow::{Context as _, bail, ensure};
use base64::{Engine as _, engine::general_purpose::STANDARD as BASE64};
use ed25519_dalek::{Signature, VerifyingKey};
use serde::{Deserialize, Serialize};

/// The public halves of the keys releases are signed with. More than one while a key is replaced: the release that brings the
/// new one is still signed with the old one.
pub const PUBLIC_KEYS: &[&str] = &[include_str!("../public.key")];

/// The name of the file on the page of a release.
pub const FILE: &str = "bolttext-update.json";
const PRODUCT: &str = "bolttext";
/// What is signed begins with this, so that no signature made for something else fits.
const CONTEXT: &str = "bolttext-update-v1\n";
/// A copy that is out refuses a larger one for ever. Today it has a tenth of a hundredth of it.
pub const LONGEST: usize = 1 << 20;
const LARGEST: u64 = 1 << 30;

/// `major.minor.patch`, compared as numbers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version(pub u32, pub u32, pub u32);

impl Version {
    /// `0.6.0` and nothing else: releases have no suffixes.
    pub fn parse(text: &str) -> Option<Self> {
        let mut parts = text.trim().split('.').map(|part| {
            let plain = !part.is_empty() && part.len() <= 9 && part.bytes().all(|b| b.is_ascii_digit());
            plain.then(|| part.parse().ok()).flatten()
        });
        let version = Self(parts.next()??, parts.next()??, parts.next()??);
        parts.next().is_none().then_some(version)
    }
}

/// `11.0` of `11.0.1`: what the version of a system is compared by.
pub fn system_version(text: &str) -> Option<(u32, u32)> {
    let mut parts = text.trim().split('.').map(|part| part.parse().ok());
    Some((parts.next()??, parts.next().unwrap_or(Some(0))?))
}

/// The computers a release has a file for: what they are called in it, the name of that file, and the oldest system it starts on.
pub const SYSTEMS: [(&str, &str, Option<&str>); 5] = [
    ("windows-x64", "bolttext-setup.exe", None),
    ("windows-arm64", "bolttext-setup-arm64.exe", None),
    // `MACOSX_DEPLOYMENT_TARGET` in packaging/macos/build.sh.
    ("macos", "bolttext-update-macos.tar.xz", Some("11.0")),
    // The glibc of packaging/linux/base.Containerfile.
    ("linux-x86_64", "bolttext-linux-x86_64.AppImage", Some("2.28")),
    ("linux-arm64", "bolttext-linux-arm64.AppImage", Some("2.28")),
];

/// What this computer is called there.
pub fn here() -> &'static str {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("windows", "aarch64") => "windows-arm64",
        ("windows", _) => "windows-x64",
        ("macos", _) => "macos",
        (_, "aarch64") => "linux-arm64",
        _ => "linux-x86_64",
    }
}

/// A file of the release, and what it must be like.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Pack {
    pub file: String,
    pub size: u64,
    /// Small hexadecimal letters.
    pub sha256: String,
    /// The oldest system it starts on: a version of macOS, or of glibc.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub needs: Option<String>,
}

impl Pack {
    fn check(&self) -> anyhow::Result<()> {
        // It becomes a part of an address, and of the name of a file here.
        let plain = |b: u8| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.');
        let named = self.file.bytes().all(plain) && !self.file.starts_with('.') && self.file.contains('.');
        ensure!(named, "{:?} is no name for a file", self.file);
        ensure!((1..=LARGEST).contains(&self.size), "{}: its size makes no sense", self.file);
        let hex = |b: u8| matches!(b, b'0'..=b'9' | b'a'..=b'f');
        ensure!(self.sha256.len() == 64 && self.sha256.bytes().all(hex), "{}: its sum makes no sense", self.file);
        ensure!(
            self.needs.as_deref().is_none_or(|needs| system_version(needs).is_some()),
            "{}: needs what?",
            self.file
        );
        Ok(())
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Manifest {
    pub product: String,
    pub version: String,
    /// Seconds since 1970.
    #[serde(default)]
    pub published: u64,
    /// By the names of `SYSTEMS`. An older program passes over those it does not know.
    pub files: BTreeMap<String, Pack>,
}

/// The file as it is: the manifest as text, signed letter by letter, and the signature. One file, so that the two are always of
/// the same release.
#[derive(Serialize, Deserialize)]
struct Envelope {
    manifest: String,
    signature: String,
}

impl Manifest {
    pub fn new(version: &str, published: u64, files: BTreeMap<String, Pack>) -> Self {
        Self { product: PRODUCT.into(), version: version.into(), published, files }
    }

    pub fn number(&self) -> Option<Version> {
        Version::parse(&self.version)
    }

    /// The file for a computer whose system has this version. None: the release has nothing for it.
    pub fn pack(&self, system: &str, version: (u32, u32)) -> Option<&Pack> {
        let pack = self.files.get(system)?;
        let starts = pack.needs.as_deref().is_none_or(|needs| system_version(needs).is_some_and(|v| v <= version));
        starts.then_some(pack)
    }

    fn check(&self) -> anyhow::Result<()> {
        ensure!(self.product == PRODUCT, "it is for another program");
        ensure!(self.number().is_some(), "its version is none");
        self.files.values().try_for_each(Pack::check)
    }

    /// What is signed, without the words before it.
    pub fn text(&self) -> anyhow::Result<String> {
        self.check()?;
        Ok(serde_json::to_string(self)?)
    }

    /// Reads the file, and takes it only when one of the keys has signed it.
    pub fn open(bytes: &[u8], keys: &[&str]) -> anyhow::Result<Self> {
        ensure!(bytes.len() <= LONGEST, "it is too long");
        let envelope: Envelope = serde_json::from_slice(bytes).context("it cannot be read")?;
        let signature = BASE64.decode(envelope.signature.trim()).context("its signature cannot be read")?;
        let signature = Signature::from_slice(&signature).context("its signature cannot be read")?;
        let signed = signed_text(&envelope.manifest);
        let fits = |key: &&str| {
            let key = BASE64.decode(key.trim()).ok()?;
            VerifyingKey::from_bytes(key.as_slice().try_into().ok()?).ok()?.verify_strict(&signed, &signature).ok()
        };
        if keys.iter().find_map(fits).is_none() {
            bail!("the signature is not that of BoltText");
        }
        let this: Self = serde_json::from_str(&envelope.manifest).context("it cannot be read")?;
        this.check()?;
        Ok(this)
    }
}

/// The very bytes that get the signature.
pub fn signed_text(manifest: &str) -> Vec<u8> {
    [CONTEXT.as_bytes(), manifest.as_bytes()].concat()
}

#[cfg(test)]
pub(crate) mod tests {
    use ed25519_dalek::{Signer as _, SigningKey};

    use super::*;

    /// A pair of keys, for tests alone.
    pub fn keys(seed: u8) -> (SigningKey, String) {
        let key = SigningKey::from_bytes(&[seed; 32]);
        let public = BASE64.encode(key.verifying_key().as_bytes());
        (key, public)
    }

    pub fn seal(manifest: &Manifest, key: &SigningKey) -> Vec<u8> {
        let manifest = manifest.text().unwrap();
        let signature = BASE64.encode(key.sign(&signed_text(&manifest)).to_bytes());
        serde_json::to_vec(&Envelope { manifest, signature }).unwrap()
    }

    pub fn of(version: &str) -> Manifest {
        let pack = |(name, file, needs): (&str, &str, Option<&str>)| {
            (name.into(), Pack { file: file.into(), size: 9, sha256: "ab".repeat(32), needs: needs.map(Into::into) })
        };
        Manifest::new(version, 1_798_000_000, SYSTEMS.into_iter().map(pack).collect())
    }

    #[test]
    fn versions_are_numbers() {
        let v = |text| Version::parse(text).unwrap();
        assert!(v("0.6.10") > v("0.6.9") && v("0.10.0") > v("0.9.9") && v("1.0.0") > v("0.99.99"));
        for none in ["", "1", "1.2", "1.2.3.4", "1.2.x", "v1.2.3", "1.2.3-beta", "1..3", "1.2.+3"] {
            assert_eq!(Version::parse(none), None, "{none}");
        }
        assert_eq!(
            (system_version("27.3.1"), system_version("14"), system_version("x")),
            (Some((27, 3)), Some((14, 0)), None)
        );
    }

    #[test]
    fn only_what_is_signed_is_taken() {
        let ((key, public), (_, other)) = (keys(7), keys(8));
        let manifest = of("0.7.0");
        let sealed = seal(&manifest, &key);
        assert_eq!(Manifest::open(&sealed, &[&public]).unwrap(), manifest);
        assert!(Manifest::open(&sealed, &[&other, &format!("{public}\n")]).is_ok(), "an older key beside the new one");
        assert!(Manifest::open(&sealed, &[&other]).is_err() && Manifest::open(&sealed, &[]).is_err());
        let text = String::from_utf8(sealed).unwrap();
        for (was, is) in [("0.7.0", "9.9.9"), ("abab", "cdcd")] {
            let forged = text.replace(was, is);
            assert_ne!(forged, text);
            assert!(Manifest::open(forged.as_bytes(), &[&public]).is_err(), "{is}");
        }
        assert!(Manifest::open(b"<html>404</html>", &[&public]).is_err());
        assert!(Manifest::open(&vec![b' '; LONGEST + 1], &[&public]).is_err());
    }

    #[test]
    fn what_makes_no_sense_is_not_signed() {
        let with = |change: fn(&mut Pack)| {
            let mut manifest = of("0.7.0");
            change(manifest.files.get_mut("macos").unwrap());
            manifest.text().is_ok()
        };
        assert!(with(|_| {}));
        assert!(!with(|pack| pack.file = "../bolttext.exe".into()) && !with(|pack| pack.file = ".exe".into()));
        assert!(!with(|pack| pack.size = 0) && !with(|pack| pack.sha256 = "AB".repeat(32)));
        assert!(!with(|pack| pack.needs = Some("new".into())));
        assert!(of("0.7").text().is_err());
        assert!(Manifest { product: "bolttorrent".into(), ..of("0.7.0") }.text().is_err());
    }

    #[test]
    fn each_computer_gets_its_file() {
        let mut manifest = of("0.7.0");
        let file = |manifest: &Manifest, system, version| manifest.pack(system, version).map(|pack| pack.file.clone());
        assert_eq!(file(&manifest, "windows-x64", (0, 0)).as_deref(), Some("bolttext-setup.exe"));
        assert_eq!(file(&manifest, "macos", (11, 0)).as_deref(), Some("bolttext-update-macos.tar.xz"));
        assert_eq!(file(&manifest, "macos", (10, 15)), None, "too old a system for it");
        assert_eq!(file(&manifest, "linux-arm64", (2, 27)), None);
        manifest.files.remove("windows-arm64");
        assert_eq!(file(&manifest, "windows-arm64", (0, 0)), None, "this release has none");
        assert!(SYSTEMS.iter().any(|system| system.0 == here()));
    }

    /// Something that a later version says besides is passed over.
    #[test]
    fn a_later_file_is_read() {
        let (key, public) = keys(7);
        let text = of("0.7.0").text().unwrap();
        let text = text
            .replacen('{', "{\"news\":[1,2],", 1)
            .replace("\"macos\"", "\"haiku\":{\"file\":\"a.hpkg\",\"size\":3,\"sha256\":\"");
        // The second one is broken on purpose: only the first change is a file that can be read.
        assert!(serde_json::from_str::<Manifest>(&text).is_err());
        let manifest = of("0.7.0").text().unwrap().replacen('{', "{\"news\":[1,2],", 1);
        let signature = BASE64.encode(key.sign(&signed_text(&manifest)).to_bytes());
        let sealed = serde_json::to_vec(&Envelope { manifest, signature }).unwrap();
        assert_eq!(Manifest::open(&sealed, &[&public]).unwrap(), of("0.7.0"));
    }

    #[test]
    fn the_keys_of_the_program_are_keys() {
        assert!(!PUBLIC_KEYS.is_empty());
        for key in PUBLIC_KEYS {
            let key = BASE64.decode(key.trim()).unwrap();
            assert!(VerifyingKey::from_bytes(key.as_slice().try_into().unwrap()).is_ok());
        }
    }
}
