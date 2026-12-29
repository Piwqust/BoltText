//! BoltText updates itself from its releases on GitHub.
//!
//! 1. Twice a day, and when somebody asks, it reads `bolttext-update.json` of the latest release (`fetch`). That is signed
//!    (`manifest`); anything else is refused.
//! 2. The file of a newer version for this computer is fetched into `<data>/updates`, and kept only when its size and its sum are
//!    those that were signed. On Windows it is the installer, on a Mac the packed app, on Linux the AppImage.
//! 3. The person presses the button. On Windows the installer puts the new files into place while the window stands
//!    (`bolttext-handover`). On a Mac and on Linux the program does it itself, as a helper that waits until it has ended
//!    (`mac`, `linux`): old and new change places in one step, and back again if the new one does not start.
//! 4. The next start sees what became of it.
//!
//! A copy that was not installed (the zip, a build, one from a package of Linux) is never changed: it only hears of new versions.
//!
//! Everything here waits for the disk and for the net: it is for a thread of its own.

mod fetch;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod mac;
pub mod manifest;
mod place;

use std::{
    fs, io,
    path::{Path, PathBuf},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize, de::DeserializeOwned};
use sha2::{Digest as _, Sha256};

use crate::{
    fetch::Trouble,
    manifest::{LONGEST, Manifest, PUBLIC_KEYS, Pack, Version},
    place::Place,
};
pub use crate::{
    fetch::Trouble as Offline,
    place::{Package, Standing},
};

/// The version of this program. `tools/update_test.py` builds it once more as a higher one.
pub const VERSION: &str = match option_env!("BOLTTEXT_BUILD_VERSION") {
    Some(version) => version,
    None => env!("CARGO_PKG_VERSION"),
};
const REPOSITORY: &str = "https://github.com/Piwqust/BoltText";

/// The public half of a key that was made for one check. Only a build that has it listens to `BOLTTEXT_UPDATE_BASE`, a server on
/// this computer, and to `BOLTTEXT_UPDATE_ROOT`, a folder that stands for the computer. Such a build is never given to anybody:
/// packaging looks for these words.
const CHECK_KEY: Option<&str> = option_env!("BOLTTEXT_BUILD_CHECK_KEY");
pub const FOR_CHECKS: Option<&str> = match CHECK_KEY {
    Some(_) => Some("This BoltText was built for a check: it trusts updates that are signed with a key made for it."),
    None => None,
};

/// Between two looks.
const EVERY: Duration = Duration::from_secs(12 * 3600);
/// After one that found no answer.
const AGAIN: Duration = Duration::from_secs(3600);
/// An installer that has said nothing for so long will not say anything.
const PATIENCE: u64 = 10 * 60;

/// Why it did not work out.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Fault {
    /// GitHub did not answer. The reason is in English.
    Offline(String),
    /// What came is not what was signed.
    Untrusted(String),
    NoSpace,
    Disk(String),
    /// The installer, or the helper, has ended with this number. None: it said nothing.
    Install(Option<i32>),
    /// The system does not let the program be changed.
    NotAllowed,
    Stopped,
}

impl From<Trouble> for Fault {
    fn from(trouble: Trouble) -> Self {
        match trouble {
            Trouble::NotThere => Self::Offline("the page of the release has no such file".into()),
            Trouble::Offline(why) => Self::Offline(why),
            Trouble::Stopped => Self::Stopped,
        }
    }
}

impl From<io::Error> for Fault {
    fn from(error: io::Error) -> Self {
        match error.kind() {
            io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded => Self::NoSpace,
            _ => Self::Disk(error.to_string()),
        }
    }
}

/// A version that is newer than this one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    pub version: String,
    pack: Pack,
    /// The signed file as it came.
    raw: Vec<u8>,
}

impl Found {
    /// One that there is not, for looking at the window.
    pub fn pretended(version: &str) -> Self {
        let pack = Pack { file: "none.exe".into(), size: 1, sha256: String::new(), needs: None };
        Self { version: version.into(), pack, raw: Vec::new() }
    }

    /// How much there is to fetch.
    pub fn size(&self) -> u64 {
        self.pack.size
    }

    /// Where one reads about it.
    pub fn page(&self) -> String {
        format!("{REPOSITORY}/releases/tag/v{}", self.version)
    }
}

/// What a start finds.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Begun {
    /// It was tried the last time, and this is still the old version.
    pub fault: Option<Fault>,
    /// It was fetched the last time and waits.
    pub ready: Option<Found>,
}

/// `updates/state.json`
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
struct Memo {
    /// When there was an answer, and when there was none, in seconds since 1970.
    looked: Option<u64>,
    failed: Option<u64>,
    pending: Option<Pending>,
}

/// Somebody has begun to put another version into place.
#[derive(Serialize, Deserialize, Clone, Debug)]
struct Pending {
    to: String,
    at: u64,
}

/// Where versions come from, and what they are measured against.
struct Source {
    base: String,
    keys: Vec<String>,
    current: String,
    system: &'static str,
    /// The version of the system.
    of: (u32, u32),
}

pub struct Updates {
    source: Source,
    folder: PathBuf,
    place: Place,
}

/// What is under way after `Updates::install`.
#[derive(Debug)]
pub enum Under {
    /// The installer runs, and asks this program to make way when it is ready.
    Installer(std::process::Child),
    /// Somebody waits until this program has ended.
    Waits,
}

impl Updates {
    /// `data`: the folder of the settings.
    pub fn new(data: &Path) -> Self {
        let base = std::env::var("BOLTTEXT_UPDATE_BASE").ok().filter(|_| CHECK_KEY.is_some());
        let root = std::env::var_os("BOLTTEXT_UPDATE_ROOT").filter(|_| CHECK_KEY.is_some()).map(PathBuf::from);
        let keys = PUBLIC_KEYS.iter().copied().chain(CHECK_KEY.filter(|_| base.is_some()));
        let source = Source {
            base: base.unwrap_or_else(|| REPOSITORY.into()),
            keys: keys.map(Into::into).collect(),
            current: VERSION.into(),
            system: manifest::here(),
            of: place::system(),
        };
        let place = std::env::current_exe().map_or(Place::Loose, |program| place::of(&program, root));
        Self { source, folder: data.join("updates"), place }
    }

    /// What this copy can do about a new version.
    pub fn standing(&self) -> Standing {
        self.place.standing()
    }

    fn current(&self) -> Version {
        Version::parse(&self.source.current).unwrap_or(Version(0, 0, 0))
    }

    fn memo(&self) -> Memo {
        read_json(&self.folder.join("state.json")).unwrap_or_default()
    }

    fn remember(&self, change: impl FnOnce(&mut Memo)) {
        let mut memo = self.memo();
        change(&mut memo);
        // Without it the next look comes a little early, no more.
        let _ = write_json(&self.folder.join("state.json"), &memo);
    }

    // ---- after a start -------------------------------------------------------------------------------

    /// What became of an update before this start, and whether a version that was fetched waits.
    pub fn begin(&self) -> Begun {
        // Whoever has put this version there waits until this file is taken away: it shows that the version starts.
        let result = self.folder.join("result");
        let code = fs::read_to_string(&result).ok().and_then(|text| text.trim().parse::<i32>().ok());
        let _ = fs::remove_file(result);
        let mut begun = Begun::default();
        if let Some(pending) = self.memo().pending {
            let there = Version::parse(&pending.to).is_some_and(|to| self.current() >= to);
            // One that is still at work is looked at by the next start.
            if there || code.is_some() || now().abs_diff(pending.at) > PATIENCE {
                self.remember(|memo| memo.pending = None);
            }
            if there {
                self.clear();
            } else if code.is_some() || now().abs_diff(pending.at) > PATIENCE {
                begun.fault = Some(if code == Some(place::REFUSED) { Fault::NotAllowed } else { Fault::Install(code) });
            }
        }
        begun.ready = self.stored();
        begun
    }

    /// Takes away what is of no use any more. The installer holds its own file for a moment after it has started this version.
    pub fn tidy(&self) {
        if !self.folder.join(manifest::FILE).exists() {
            self.clear();
        }
    }

    /// The version that was fetched, if it is whole and newer than this one. Anything else is thrown away.
    fn stored(&self) -> Option<Found> {
        let raw = fs::read(self.folder.join(manifest::FILE)).ok()?;
        let found = self.newer(raw).ok().flatten().filter(|found| self.is_ready(found));
        if found.is_none() {
            self.clear();
        }
        found
    }

    fn keys(&self) -> Vec<&str> {
        self.source.keys.iter().map(String::as_str).collect()
    }

    /// Reads a signed file. None: it brings nothing new to this computer.
    fn newer(&self, raw: Vec<u8>) -> Result<Option<Found>, Fault> {
        let manifest = Manifest::open(&raw, &self.keys()).map_err(|error| Fault::Untrusted(format!("{error:#}")))?;
        if manifest.number().is_none_or(|number| number <= self.current()) {
            return Ok(None);
        }
        let pack = manifest.pack(self.source.system, self.source.of).cloned();
        Ok(pack.map(|pack| Found { version: manifest.version, pack, raw }))
    }

    // ---- looking -------------------------------------------------------------------------------------

    /// Whether it is time to look again.
    pub fn is_due(&self) -> bool {
        let memo = self.memo();
        // A clock that was set back does not stop it.
        let long_ago = |at: Option<u64>, wait: Duration| at.is_none_or(|at| at > now() || now() - at >= wait.as_secs());
        long_ago(memo.looked, EVERY) && long_ago(memo.failed, AGAIN)
    }

    /// Asks for the latest release. None: this is it.
    pub fn look(&self) -> Result<Option<Found>, Fault> {
        let mut raw = Vec::new();
        let page = format!("{}/releases/latest/download/{}", self.source.base, manifest::FILE);
        let got = fetch::get(&page, &mut |bytes| {
            raw.extend_from_slice(bytes);
            raw.len() <= LONGEST
        });
        let found = match got {
            Ok(()) => self.newer(raw),
            Err(Trouble::Stopped) => Err(Fault::Untrusted("the signed file is too long".into())),
            Err(trouble) => Err(trouble.into()),
        };
        self.remember(|memo| match &found {
            Ok(_) => (memo.looked, memo.failed) = (Some(now()), None),
            Err(_) => memo.failed = Some(now()),
        });
        if found == Ok(None) {
            self.clear();
        }
        found
    }

    // ---- fetching ------------------------------------------------------------------------------------

    fn pack_file(&self, found: &Found) -> PathBuf {
        match &self.place {
            #[cfg(target_os = "linux")]
            Place::AppImage { file } => linux::ready_path(file),
            _ => self.folder.join(format!("{}-{}", found.version, found.pack.file)),
        }
    }

    /// Fetches it and looks whether it is what was signed. `on` hears how much of it is here, from 0 to 1, and may say no.
    pub fn fetch(&self, found: &Found, on: &mut dyn FnMut(f32) -> bool) -> Result<(), Fault> {
        if self.is_ready(found) && self.stored().as_ref() == Some(found) {
            return Ok(());
        }
        self.clear();
        let done = self.fetch_pack(found, on).and_then(|()| {
            self.make_ready(found)?;
            // The last of all: where a signed file lies everything beside it is whole.
            Ok(write_whole(&self.folder.join(manifest::FILE), &found.raw)?)
        });
        if done.is_err() {
            self.clear();
        }
        done
    }

    fn fetch_pack(&self, found: &Found, on: &mut dyn FnMut(f32) -> bool) -> Result<(), Fault> {
        use io::Write as _;
        let (pack, target) = (&found.pack, self.pack_file(found));
        fs::create_dir_all(&self.folder)?;
        let part = with_end(&target, ".part");
        let mut file = fs::File::create(&part)?;
        let (mut sum, mut here, mut broken) = (Sha256::new(), 0u64, None);
        let address = format!("{}/releases/download/v{}/{}", self.source.base, found.version, pack.file);
        let got = fetch::get(&address, &mut |bytes| {
            here += bytes.len() as u64;
            sum.update(bytes);
            if here > pack.size {
                broken = Some(Fault::Untrusted("the file is larger than the one that was signed".into()));
            } else if let Err(error) = file.write_all(bytes) {
                broken = Some(error.into());
            }
            broken.is_none() && on(here as f32 / pack.size as f32)
        });
        if let Some(fault) = broken {
            return Err(fault);
        }
        got?;
        if here != pack.size || hex(&sum.finalize()) != pack.sha256 {
            return Err(Fault::Untrusted("the file is not the one that was signed".into()));
        }
        file.sync_all()?;
        drop(file);
        Ok(fs::rename(part, target)?)
    }

    /// What can be done while the program still runs is done now.
    fn make_ready(&self, found: &Found) -> Result<(), Fault> {
        match &self.place {
            #[cfg(target_os = "macos")]
            Place::Bundle { app } => {
                let pack = self.pack_file(found);
                mac::make_ready(&pack, &mac::ready_path(&self.folder, app), app, &found.version)?;
                // The app itself is here now.
                let _ = fs::remove_file(pack);
                Ok(())
            }
            #[cfg(target_os = "linux")]
            Place::AppImage { file } => linux::make_ready(&self.pack_file(found), file),
            _ => {
                let _ = found;
                Ok(())
            }
        }
    }

    /// What `install` is about to use is there, and is what was signed.
    fn is_ready(&self, found: &Found) -> bool {
        #[cfg(target_os = "macos")]
        if let Place::Bundle { app } = &self.place {
            return mac::is_ready(&mac::ready_path(&self.folder, app), app, &found.version);
        }
        is_whole(&self.pack_file(found), &found.pack)
    }

    /// What was fetched goes; what is remembered stays.
    fn clear(&self) {
        // The signed file first: without it nothing beside it counts.
        let _ = fs::remove_file(self.folder.join(manifest::FILE));
        for file in fs::read_dir(&self.folder).into_iter().flatten().flatten() {
            let name = file.file_name().to_string_lossy().into_owned();
            // The installer that has just started this version may hold its own file: the next time takes it.
            if name.contains("-bolttext-") {
                let _ = fs::remove_file(file.path());
            }
        }
        #[cfg(target_os = "macos")]
        if let Place::Bundle { app } = &self.place {
            mac::clear(&mac::ready_path(&self.folder, app));
        }
        #[cfg(target_os = "linux")]
        if let Place::AppImage { file } = &self.place {
            linux::clear(file);
        }
    }

    // ---- putting it into place -------------------------------------------------------------------------

    /// Begins to put into place what `fetch` has brought. `words`: how the next one is started, where that is ours to say.
    pub fn install(&self, found: &Found, words: &[String]) -> Result<Under, Fault> {
        // Looked at once more: it may have lain there for days.
        if !self.is_ready(found) {
            self.clear();
            return Err(Fault::Untrusted("what was fetched has changed since".into()));
        }
        let result = self.folder.join("result");
        let _ = fs::remove_file(&result);
        self.remember(|memo| memo.pending = Some(Pending { to: found.version.clone(), at: now() }));
        let begun = self.start(found, &result, words);
        if begun.is_err() {
            self.gave_up();
        }
        begun
    }

    /// Nothing came of it, and this program knows already.
    pub fn gave_up(&self) {
        self.remember(|memo| memo.pending = None);
        let _ = fs::remove_file(self.folder.join("result"));
    }

    fn start(&self, found: &Found, result: &Path, words: &[String]) -> Result<Under, Fault> {
        match &self.place {
            #[cfg(windows)]
            Place::Installed { root } => {
                let mut all = vec!["--update".into(), "--result".into(), result.as_os_str().to_owned()];
                if let Some(root) = root {
                    all.extend(["--root".into(), root.as_os_str().to_owned(), "--launch-args".into()]);
                    all.push(words.join(" ").into());
                }
                Ok(Under::Installer(place::start(&self.pack_file(found), &all)?))
            }
            #[cfg(target_os = "macos")]
            Place::Bundle { app } => {
                let own = mac::Bundle::read(app).map_err(|error| Fault::Disk(format!("{error:#}")))?;
                let job = mac::Job {
                    wait: std::process::id() as i32,
                    ready: mac::ready_path(&self.folder, app),
                    app: app.clone(),
                    id: own.id,
                    from: self.source.current.clone(),
                    to: found.version.clone(),
                    words: words.to_vec(),
                    result: result.to_owned(),
                };
                mac::start(&own.program, &self.folder.join("job.json"), &job)?;
                Ok(Under::Waits)
            }
            #[cfg(target_os = "linux")]
            Place::AppImage { file } => {
                let job = linux::Job {
                    wait: std::process::id() as i32,
                    file: file.clone(),
                    was: linux::Stamp::of(file)?,
                    ready: linux::ready_path(file),
                    pack: found.pack.clone(),
                    words: words.to_vec(),
                    result: result.to_owned(),
                };
                linux::start(&self.folder.join("job.json"), &job)?;
                Ok(Under::Waits)
            }
            _ => {
                let _ = (found, result, words);
                Err(Fault::NotAllowed)
            }
        }
    }
}

/// The program as its own helper, which puts the next version into its place. It is asked before anything else, with the words
/// after the name of the program. None: it was started as usual.
pub fn helper(words: impl IntoIterator<Item = std::ffi::OsString>) -> Option<i32> {
    let mut words = words.into_iter();
    if words.next()? != HELPER {
        return None;
    }
    let job = PathBuf::from(words.next()?);
    #[cfg(target_os = "macos")]
    return Some(mac::help(&job));
    #[cfg(target_os = "linux")]
    return Some(linux::help(&job));
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    {
        let _ = job;
        Some(2)
    }
}

/// Starts this program anew with these words, beside the one that runs: whatever stands where it was started from by now.
#[cfg(unix)]
pub fn start_again(words: &[String]) -> std::io::Result<()> {
    #[cfg(target_os = "macos")]
    return mac::start_again(words);
    #[cfg(target_os = "linux")]
    return linux::start_again(words);
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    {
        let _ = words;
        Err(std::io::ErrorKind::Unsupported.into())
    }
}

/// The word that makes the program its own helper.
const HELPER: &str = "--finish-update";

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |gone| gone.as_secs())
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn with_end(path: &Path, end: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(end);
    name.into()
}

/// The size and the sum of a file.
pub fn measure(file: &Path) -> io::Result<(u64, String)> {
    let mut file = fs::File::open(file)?;
    let mut sum = Sha256::new();
    let mut bytes = vec![0u8; 1 << 18];
    let mut size = 0;
    loop {
        match io::Read::read(&mut file, &mut bytes)? {
            0 => return Ok((size, hex(&sum.finalize()))),
            read => {
                size += read as u64;
                sum.update(&bytes[..read]);
            }
        }
    }
}

/// The file is there, and is the one that was signed.
fn is_whole(file: &Path, pack: &Pack) -> bool {
    file.metadata().is_ok_and(|about| about.len() == pack.size)
        && measure(file).is_ok_and(|(_, sum)| sum == pack.sha256)
}

/// Beside it first, on the disk, and then in its place.
fn write_whole(file: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(folder) = file.parent() {
        fs::create_dir_all(folder)?;
    }
    let part = with_end(file, ".new");
    let mut new = fs::File::create(&part)?;
    io::Write::write_all(&mut new, bytes)?;
    new.sync_all()?;
    drop(new);
    fs::rename(part, file)
}

fn write_json(file: &Path, what: &impl Serialize) -> io::Result<()> {
    write_whole(file, &serde_json::to_vec(what)?)
}

fn read_json<T: DeserializeOwned>(file: &Path) -> Option<T> {
    serde_json::from_slice(&fs::read(file).ok()?).ok()
}

#[cfg(test)]
mod tests;
