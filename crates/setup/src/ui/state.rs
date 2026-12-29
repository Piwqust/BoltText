//! What the window knows and shows. Nothing here touches the computer but `State::read`, and that one only looks.

use std::path::PathBuf;

use bolttext_setup::{
    Action, Options, SetupError,
    i18n::t,
    payload::Payload,
    plan::Step,
    run::Event,
    state::{Data, data, detect, options_now},
    sys::System,
    version::{Relation, relation},
};

use super::stage::Pose;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Screen {
    /// What can be chosen, and the button that begins.
    Home,
    Work,
    Done,
    /// Is it to be removed?
    Ask,
    Removed,
    Trouble,
}

/// How far the work is.
#[derive(Clone, Debug, Default)]
pub struct Progress {
    /// From 0 to 1, and it never grows less.
    pub part: f32,
    pub step: Option<Step>,
    pub undoing: bool,
    steps: usize,
    /// Which of the steps writes the files.
    files_at: Option<usize>,
}

/// Up to here the installer looks whether it is whole, and up to there it writes the files. The rest are the steps after
/// that.
const CHECKED: f32 = 0.08;
const WRITTEN: f32 = 0.88;

impl Progress {
    /// Hears what is done of an installation, or of a removal, which has no files to write.
    fn hear(&mut self, event: &Event, writes: bool) {
        let share = |done: u64, total: u64| if total == 0 { 1.0 } else { (done as f64 / total as f64) as f32 };
        let part = match *event {
            Event::Checking { done, total } => CHECKED * share(done, total),
            Event::Begin { steps } => {
                self.steps = steps;
                0.0
            }
            Event::Bytes { done, total } => CHECKED + (WRITTEN - CHECKED) * share(done, total),
            Event::Step { index, step } => {
                self.step = Some(step);
                if step == Step::StageFiles {
                    self.files_at = Some(index);
                }
                match self.files_at {
                    Some(at) if index > at => {
                        let after = share((index - at - 1) as u64, (self.steps - at - 1) as u64);
                        WRITTEN + (1.0 - WRITTEN) * after
                    }
                    _ if writes => CHECKED,
                    _ => share(index as u64, self.steps as u64),
                }
            }
            Event::Undoing => {
                self.undoing = true;
                0.0
            }
            Event::Note(_) | Event::Opened { .. } => 0.0,
        };
        self.part = self.part.max(part.min(1.0));
    }
}

/// What to do about a trouble.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cure {
    Again,
    /// The program does not go by itself. This one is red.
    ForceClose,
    /// A newer one is there.
    OpenOrGoBack,
    Download,
    /// Nothing is there. It can be installed, if the files are there.
    Install,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Trouble {
    pub title: String,
    pub advice: String,
    pub cure: Cure,
}

impl Trouble {
    pub fn of(error: &SetupError) -> Self {
        let cure = match error {
            SetupError::StillRuns { .. } => Cure::ForceClose,
            SetupError::Newer { .. } => Cure::OpenOrGoBack,
            SetupError::Damaged { .. } | SetupError::NoPayload => Cure::Download,
            SetupError::NotInstalled => Cure::Install,
            _ => Cure::Again,
        };
        Self { title: error.title().into(), advice: error.advice(), cure }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    Texts,
    Code,
    Path,
    Desktop,
}

#[derive(Clone, Debug)]
pub struct State {
    pub screen: Screen,
    /// As the ticks stand, and as they are in the BoltText that is there.
    pub options: Options,
    pub options_now: Options,
    pub installed: Option<String>,
    pub ours: Option<String>,
    pub relation: Option<Relation>,
    /// The size of the files this installer brings.
    pub size: u64,
    pub app: Option<PathBuf>,
    pub data: Option<Data>,
    pub delete_data: bool,
    /// The kinds of files that Windows opens in another program because somebody once said so.
    pub kept: Vec<&'static str>,
    pub action: Action,
    pub progress: Progress,
    /// It takes longer than usual, and somebody may want to stop it.
    pub is_slow: bool,
    /// What the page says about it.
    pub says: &'static str,
    pub trouble: Option<Trouble>,
    pub notes: Vec<String>,
    /// A tick was changed in the BoltText that is there.
    pub saved: bool,
    /// The page to go back to, and nothing if the window goes.
    pub back: Option<Screen>,
}

impl State {
    pub fn new(ours: Option<String>, size: u64) -> Self {
        Self {
            screen: Screen::Home,
            options: Options::default(),
            options_now: Options::default(),
            installed: None,
            ours,
            relation: None,
            size,
            app: None,
            data: None,
            delete_data: false,
            kept: Vec::new(),
            action: Action::Install,
            progress: Progress::default(),
            is_slow: false,
            says: "",
            trouble: None,
            notes: Vec::new(),
            saved: false,
            back: None,
        }
    }

    /// Looks at the computer.
    pub fn read(&mut self, sys: &System, payload: Option<&Payload>) {
        let installed = detect(sys);
        self.relation = None;
        if let (Some(installed), Some(payload)) = (&installed, payload) {
            let ours = &payload.manifest;
            self.relation =
                Some(relation(installed.version.as_deref(), &ours.version, installed.has_files(&ours.files)));
        }
        self.options_now = installed.as_ref().map(|installed| options_now(sys, installed)).unwrap_or_default();
        self.app = installed.as_ref().filter(|installed| !installed.broken).map(|installed| installed.app());
        self.installed = installed.map(|installed| installed.version.unwrap_or_else(|| "?".into()));
        self.data = data(sys);
        self.kept = if self.options_now.texts { kept(sys) } else { Vec::new() };
    }

    /// The very BoltText of this installer is there, or it brings none.
    pub fn is_same(&self) -> bool {
        self.installed.is_some() && matches!(self.relation, None | Some(Relation::Same))
    }

    pub fn is_on(&self, choice: Choice) -> bool {
        match choice {
            Choice::Texts => self.options.texts,
            Choice::Code => self.options.code,
            Choice::Path => self.options.path,
            Choice::Desktop => self.options.desktop,
        }
    }

    pub fn flip(&mut self, choice: Choice) {
        let options = &mut self.options;
        let on = match choice {
            Choice::Texts => &mut options.texts,
            Choice::Code => &mut options.code,
            Choice::Path => &mut options.path,
            Choice::Desktop => &mut options.desktop,
        };
        *on = !*on;
    }

    pub fn begin(&mut self, action: Action) {
        self.action = action;
        self.progress = Progress::default();
        self.is_slow = false;
        self.trouble = None;
        self.notes.clear();
        self.saved = false;
    }

    pub fn hear(&mut self, event: &Event) {
        self.progress.hear(event, matches!(self.action, Action::Install | Action::Repair));
        if let Event::Note(note) = event {
            self.notes.push(note.clone());
        }
    }

    /// Nobody has to go on with it: the files are not all there yet.
    pub fn can_stop(&self) -> bool {
        let installs = matches!(self.action, Action::Install | Action::Repair);
        self.screen == Screen::Work && installs && self.progress.part < WRITTEN && !self.progress.undoing
    }

    /// What is being done now.
    pub fn doing(&self) -> &'static str {
        match self.progress.step {
            _ if self.progress.undoing => t("Putting everything back", "Возвращаем всё как было"),
            None if self.action == Action::Uninstall => Step::GiveBack.label(),
            None if self.action == Action::Repair => t("Looking at the files", "Проверяем файлы"),
            None | Some(Step::CheckSpace) => Step::StageFiles.label(),
            Some(step) => step.label(),
        }
    }

    /// What the selection over the name shows.
    pub fn pose(&self) -> Pose {
        let rests = if self.installed.is_some() { Pose::There } else { Pose::Absent };
        match self.screen {
            Screen::Work if self.progress.undoing => rests,
            Screen::Work if self.action == Action::Uninstall => Pose::TakenBack(self.progress.part),
            Screen::Work => Pose::Drawn(self.progress.part),
            Screen::Done => Pose::There,
            Screen::Removed => Pose::Gone,
            Screen::Home | Screen::Ask | Screen::Trouble => rests,
        }
    }
}

/// Windows keeps a list of its own of what opens which file, and lets only the person change it.
fn kept(sys: &System) -> Vec<&'static str> {
    let chosen = |ending: &str| {
        let key = format!("Microsoft\\Windows\\CurrentVersion\\Explorer\\FileExts\\{ending}\\UserChoice");
        sys.reg().text(&sys.root.at(&key), "ProgId")
    };
    let ours = |name: &str| name.starts_with("BoltText.") || name.eq_ignore_ascii_case("Applications\\BoltText.exe");
    [".md", ".txt"].into_iter().filter(|ending| chosen(ending).is_some_and(|name| !ours(&name))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hears(action: Action, events: &[Event]) -> Vec<f32> {
        let mut state = State::new(Some("0.7.0".into()), 100);
        state.begin(action);
        events
            .iter()
            .map(|event| {
                state.hear(event);
                state.progress.part
            })
            .collect()
    }

    #[test]
    fn the_number_is_that_of_the_bytes_and_never_goes_back() {
        let step = |index, step| Event::Step { index, step };
        let parts = hears(
            Action::Install,
            &[
                Event::Checking { done: 50, total: 100 },
                Event::Begin { steps: 5 },
                step(0, Step::CheckSpace),
                step(1, Step::StageFiles),
                Event::Bytes { done: 50, total: 100 },
                Event::Bytes { done: 100, total: 100 },
                step(2, Step::PlaceFiles),
                step(3, Step::Entry),
                step(4, Step::Finish),
                Event::Opened { window: true },
            ],
        );
        assert!(parts.is_sorted(), "{parts:?}");
        assert_eq!((parts[0], parts[3], parts[5]), (CHECKED / 2.0, CHECKED, WRITTEN));
        assert!((parts[4] - (CHECKED + WRITTEN) / 2.0).abs() < 1e-5);
        assert!(parts[8] > parts[7] && parts[9] < 1.0, "the end is for whoever has heard that it is done");
        // One that has nothing to write.
        let parts =
            hears(Action::Repair, &[Event::Begin { steps: 3 }, step(0, Step::StageFiles), step(1, Step::Kinds)]);
        assert_eq!(parts, [0.0, CHECKED, WRITTEN]);
        let parts =
            hears(Action::Uninstall, &[Event::Begin { steps: 4 }, step(0, Step::CloseApp), step(2, Step::GiveBack)]);
        assert_eq!(parts, [0.0, 0.0, 0.5]);
    }

    #[test]
    fn the_name_shows_what_is_there() {
        let mut state = State::new(Some("0.7.0".into()), 100);
        assert_eq!(state.pose(), Pose::Absent);
        (state.screen, state.progress.part) = (Screen::Work, 0.5);
        assert_eq!(state.pose(), Pose::Drawn(0.5));
        assert!(state.can_stop());
        state.hear(&Event::Undoing);
        assert_eq!((state.pose(), state.can_stop()), (Pose::Absent, false));
        state.installed = Some("0.6.0".into());
        assert_eq!(state.pose(), Pose::There, "the older one is still there");
        state.begin(Action::Uninstall);
        assert_eq!((state.pose(), state.can_stop()), (Pose::TakenBack(0.0), false));
    }
}
