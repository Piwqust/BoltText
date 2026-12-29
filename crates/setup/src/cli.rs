//! The words the installer understands.

use std::{ffi::OsString, path::PathBuf};

use bolttext_setup::{
    Action, Options,
    leave::{MOVED, RESULT, WAITS},
};

pub const HELP: &str = "\
bolttext-setup puts BoltText into place for the person who runs it. No administrator is needed.

  bolttext-setup                the window
  bolttext-setup --quiet        no window: installs BoltText, or brings a newer one. One that runs keeps what is open
                                in it and is there again afterwards. `/VERYSILENT` and `/SILENT` mean the same

  --install --repair --modify --uninstall
                                what to do. --update is --install --quiet
  --texts on|off   --code on|off   --path on|off   --desktop on|off
                                what opens in BoltText, the command in a terminal, the shortcut on the desktop. What is
                                not named stays as it is
  --launch                      BoltText starts afterwards, even if it did not run
  --force                       puts an older BoltText over a newer one
  --force-close                 ends a BoltText that does not end by itself
  --delete-data                 with --uninstall: settings and drafts go into the recycle bin
  --dir <folder>                another folder, for the first installation
  --log <file>                  what was done is written down there
  --verify                      looks whether this file is whole, and what is in it
  --lang en|ru   --dark   --light

A script gets one of these numbers:
  0 done   1 failed   2 words not understood   3 BoltText does not end   4 a newer one is there   5 this file is damaged
  6 the disk or a folder   7 BoltText is not installed   8 a file is in use   9 another installer is at work   10 stopped

For checks:
  --root <folder>               stands for the computer: files, shortcuts and the registry are in there. Nothing else is touched
  --registry <key>              with --root: this key of the real registry, Software\\Rehearsal for example
  --launch-args <words>         with --root: BoltText is really started, with these words behind its own
  --offscreen                   a window that nobody sees
  --shot <file> --screen <page> a picture of a page. Without a page it says which there are
  --film <folder> [--act \"600 press install; 1500 key escape\"] [--until <ms>] [--slow <times>]
  --scale <percent>             as if on a screen of 100, 125 or 150 percent";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Cli {
    pub action: Option<Action>,
    pub quiet: bool,
    pub launch: bool,
    pub force: bool,
    pub force_close: bool,
    pub delete_data: bool,
    pub folder: Option<PathBuf>,
    pub log: Option<PathBuf>,
    pub verify: bool,
    pub help: bool,
    /// Those that are chosen in one word, as the older installer took them: `/TASKS="texts,path"`.
    pub tasks: Option<Options>,
    pub texts: Option<bool>,
    pub code: Option<bool>,
    pub path: Option<bool>,
    pub desktop: Option<bool>,
    pub russian: Option<bool>,
    pub dark: Option<bool>,
    pub root: Option<PathBuf>,
    pub registry: Option<String>,
    pub launch_args: Option<String>,
    pub offscreen: bool,
    pub shot: Option<PathBuf>,
    pub screen: Option<String>,
    pub film: Option<PathBuf>,
    pub acts: Vec<(u64, String)>,
    pub until: Option<u64>,
    pub slow: Option<f32>,
    pub scale: Option<f32>,
    /// From the installer beside the program to its copy.
    pub moved: bool,
    pub waits: Option<u32>,
    pub result: Option<PathBuf>,
}

impl Cli {
    /// What is wanted, where nothing else is said.
    pub fn options(&self, now: Options) -> Options {
        let now = self.tasks.unwrap_or(now);
        Options {
            texts: self.texts.unwrap_or(now.texts),
            code: self.code.unwrap_or(now.code),
            path: self.path.unwrap_or(now.path),
            desktop: self.desktop.unwrap_or(now.desktop),
        }
    }

    pub fn read(words: impl IntoIterator<Item = OsString>) -> Result<Self, String> {
        let mut this = Self::default();
        let mut words = words.into_iter();
        while let Some(word) = words.next() {
            let text = word.to_string_lossy().into_owned();
            // Other installers want /DIR="C:\x", and so did ours.
            let (name, with) = match text.strip_prefix('/') {
                Some(rest) => {
                    let (name, with) = rest.split_once('=').map_or((rest, None), |(name, with)| (name, Some(with)));
                    let with = with.map(|with| OsString::from(with.trim_matches('"')));
                    (format!("--{}", name.to_lowercase()), with)
                }
                None => (text.clone(), None),
            };
            let mut next = || with.clone().or_else(|| words.next()).ok_or(format!("{text} wants something after it"));
            let folder = |word: OsString| std::path::absolute(&word).unwrap_or(word.into());
            let number =
                |word: OsString| word.to_string_lossy().parse::<f32>().map_err(|_| format!("{text} wants a number"));
            let switch = |word: OsString| match word.to_str() {
                Some("on") => Ok(Some(true)),
                Some("off") => Ok(Some(false)),
                _ => Err(format!("{text} wants on or off")),
            };
            match name.as_str() {
                "--install" => this.act(Action::Install)?,
                "--repair" => this.act(Action::Repair)?,
                "--modify" => this.act(Action::Modify)?,
                "--uninstall" => this.act(Action::Uninstall)?,
                "--update" => {
                    this.act(Action::Install)?;
                    this.quiet = true;
                }
                "--quiet" | "--verysilent" | "--silent" => this.quiet = true,
                // Nothing of this kind ever happens.
                "--suppressmsgboxes" | "--norestart" | "--currentuser" | "--sp-" => {}
                "--launch" => this.launch = true,
                "--force" => this.force = true,
                "--force-close" => this.force_close = true,
                "--delete-data" => this.delete_data = true,
                "--dir" => this.folder = Some(folder(next()?)),
                "--log" => this.log = Some(folder(next()?)),
                "--tasks" => this.tasks = Some(Options::of_tasks(&next()?.to_string_lossy())),
                "--texts" => this.texts = switch(next()?)?,
                "--code" => this.code = switch(next()?)?,
                "--path" => this.path = switch(next()?)?,
                "--desktop" => this.desktop = switch(next()?)?,
                "--verify" => this.verify = true,
                "--help" | "-h" | "--?" => this.help = true,
                "--lang" => {
                    this.russian = match next()?.to_str() {
                        Some("ru") => Some(true),
                        Some("en") => Some(false),
                        _ => return Err("--lang wants en or ru".into()),
                    }
                }
                "--dark" => this.dark = Some(true),
                "--light" => this.dark = Some(false),
                "--root" => this.root = Some(folder(next()?)),
                "--registry" => this.registry = Some(next()?.to_string_lossy().into()),
                "--launch-args" => this.launch_args = Some(next()?.to_string_lossy().into()),
                "--offscreen" => this.offscreen = true,
                "--shot" => this.shot = Some(folder(next()?)),
                "--screen" => this.screen = Some(next()?.to_string_lossy().into()),
                "--film" => this.film = Some(folder(next()?)),
                "--act" => this.acts = acts(&next()?.to_string_lossy())?,
                "--until" => this.until = Some(number(next()?)? as u64),
                "--slow" => this.slow = Some(number(next()?)?),
                "--scale" => this.scale = Some(number(next()?)? / 100.0),
                MOVED => this.moved = true,
                WAITS => this.waits = Some(number(next()?)? as u32),
                RESULT => this.result = Some(folder(next()?)),
                _ => return Err(format!("{text} is not known")),
            }
        }
        this.check()?;
        Ok(this)
    }

    fn act(&mut self, action: Action) -> Result<(), String> {
        match self.action.replace(action) {
            Some(other) if other != action => Err("One thing at a time, please".into()),
            _ => Ok(()),
        }
    }

    fn check(&mut self) -> Result<(), String> {
        if self.quiet {
            self.action.get_or_insert(Action::Install);
        }
        let photographs = self.shot.is_some() || self.film.is_some();
        if photographs && !self.offscreen {
            return Err("Pictures are taken with --offscreen".into());
        }
        // Nobody would see what it does to the computer.
        if self.offscreen && self.root.is_none() && self.screen.is_none() {
            return Err("--offscreen wants --screen or --root".into());
        }
        if (self.registry.is_some() || self.launch_args.is_some()) && self.root.is_none() {
            return Err("--registry and --launch-args go with --root".into());
        }
        let outside = |key: &String| {
            let key = key.to_lowercase();
            !key.starts_with("software\\")
                || key.starts_with("software\\microsoft")
                || key.starts_with("software\\classes")
        };
        match &self.registry {
            Some(key) if outside(key) => Err("--registry wants a key of its own under Software".into()),
            _ => Ok(()),
        }
    }
}

/// "600 press install; 1500 key escape"
fn acts(text: &str) -> Result<Vec<(u64, String)>, String> {
    let acts = text.split(';').map(str::trim).filter(|act| !act.is_empty());
    acts.map(|act| {
        let (at, what) = act.split_once(' ').ok_or(format!("{act}: what then?"))?;
        Ok((at.parse().map_err(|_| format!("{act}: when?"))?, what.trim().into()))
    })
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(words: &[&str]) -> Result<Cli, String> {
        Cli::read(words.iter().map(OsString::from))
    }

    #[test]
    fn what_is_not_named_stays_as_it_is() {
        let cli = read(&["--modify", "--quiet", "--code", "on", "--path", "off"]).unwrap();
        assert_eq!((cli.action, cli.quiet), (Some(Action::Modify), true));
        let now = Options { texts: false, desktop: true, ..Options::default() };
        assert_eq!(cli.options(now), Options { texts: false, code: true, path: false, desktop: true });
        for wrong in [&["--install", "--uninstall"][..], &["--code", "maybe"], &["--code"], &["--nonsense"]] {
            assert!(read(wrong).is_err(), "{wrong:?}");
        }
    }

    /// Scripts still call the older installer like this.
    #[test]
    fn the_words_of_the_older_installer_are_understood() {
        let words =
            ["/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/LOG=\"C:\\t\\log.txt\"", "/TASKS=\"texts,code\""];
        let cli = read(&words).unwrap();
        assert_eq!((cli.action, cli.quiet, cli.launch), (Some(Action::Install), true, false));
        assert_eq!(cli.log, Some("C:\\t\\log.txt".into()));
        assert_eq!(cli.options(Options::default()), Options { texts: true, code: true, ..Options::NONE });
        assert_eq!(read(&["/SILENT", "/DIR=C:\\p q"]).unwrap().folder, Some("C:\\p q".into()));
        assert_eq!(read(&["--update"]).unwrap(), read(&["--install", "--quiet"]).unwrap());
        assert_eq!(read(&["/uninstall", "/quiet"]).unwrap().action, Some(Action::Uninstall));
    }

    #[test]
    fn checks_never_touch_the_computer() {
        assert!(read(&["--offscreen", "--shot", "a.png"]).is_err());
        assert!(read(&["--shot", "a.png", "--screen", "welcome"]).is_err());
        assert!(read(&["--registry", "Software\\Rehearsal"]).is_err());
        for key in ["Software", "Software\\Classes", "Software\\Microsoft\\Windows", "Environment"] {
            assert!(read(&["--root", "x", "--registry", key]).is_err(), "{key}");
        }
        assert!(read(&["--root", "x", "--registry", "Software\\Rehearsal"]).is_ok());
        let cli =
            read(&["--offscreen", "--film", "f", "--root", "x", "--act", "600 press install; 1500 key tab;"]).unwrap();
        assert_eq!(cli.acts, [(600, "press install".into()), (1500, "key tab".into())]);
        assert!(cli.root.unwrap().is_absolute());
        assert!(read(&["--act", "soon press install"]).is_err());
    }
}
