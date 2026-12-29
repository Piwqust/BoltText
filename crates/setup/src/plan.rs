//! What will be done, as a list of steps. It is made before anything changes.

use std::{
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use crate::{
    error::SetupError,
    former,
    i18n::t,
    payload::Payload,
    run::is_ours,
    state::{APP, Installed, Maker, Options, RECORD, options_now},
    sys::System,
    version::{Relation, relation},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// For the first time, or over an older one.
    Install,
    /// Puts back what is missing or damaged, and takes the chosen kinds of files again.
    Repair,
    /// Only the choices.
    Modify,
    Uninstall,
}

/// How long a BoltText may take to write down what is open in it and to leave.
pub const CLOSES_WITHIN: Duration = Duration::from_secs(30);
/// How long an installer without a window waits for another one.
pub const TURN_WITHIN: Duration = Duration::from_secs(600);

#[derive(Clone, Debug)]
pub struct Request {
    pub action: Action,
    /// For `Install` and `Modify`. A repair keeps those that are there.
    pub options: Options,
    /// `Uninstall`: the settings and drafts go into the recycle bin.
    pub delete_data: bool,
    /// Over a newer BoltText too.
    pub force_older: bool,
    /// Whoever does not end is ended. What is open in it since the last second may be lost.
    pub force_close: bool,
    pub closes_within: Duration,
    pub turn_wait: Duration,
    /// BoltText is started afterwards even if it did not run before.
    pub launch: bool,
    /// For the first installation: another folder.
    pub folder: Option<PathBuf>,
    /// Set by somebody who has changed their mind. Before the next step, or in the middle of the files, everything is put back.
    /// What is being removed is removed to the end.
    pub cancel: Option<Arc<AtomicBool>>,
}

impl Request {
    pub fn new(action: Action, options: Options) -> Self {
        Self {
            action,
            options,
            delete_data: false,
            force_older: false,
            force_close: false,
            closes_within: CLOSES_WITHIN,
            turn_wait: Duration::ZERO,
            launch: false,
            folder: None,
            cancel: None,
        }
    }

    pub fn is_cancelled(&self) -> bool {
        self.action != Action::Uninstall && self.cancel.as_ref().is_some_and(|cancel| cancel.load(Ordering::SeqCst))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    CheckSpace,
    /// The new files are written beside the old ones, while BoltText still runs.
    StageFiles,
    CloseApp,
    /// What `tools/install.ps1` once did is undone.
    RunScripts,
    PlaceFiles,
    WriteRecord,
    StartMenu,
    Desktop(bool),
    Kinds,
    Command(bool),
    Entry,
    /// The traces of Inno Setup go.
    ForgetInno,
    /// Nothing can fail any more: BoltText starts, and the old files go.
    Finish,
    GiveBack,
    ForgetProgram,
    RemoveShortcuts,
    RemoveEntry,
    DeleteData,
    RemoveFiles,
}

impl Step {
    /// What is being done, for the window and for the terminal.
    pub fn label(&self) -> &'static str {
        match self {
            Self::CheckSpace => t("Looking at the disk", "Проверяем место"),
            Self::StageFiles => t("Copying the files", "Копируем файлы"),
            Self::CloseApp => t("BoltText keeps what is open", "BoltText сохраняет открытое"),
            Self::RunScripts => t("Removing the older installation", "Убираем прежнюю установку"),
            Self::PlaceFiles | Self::WriteRecord => t("Putting them into place", "Раскладываем по\u{a0}местам"),
            Self::StartMenu | Self::Desktop(_) => t("Making the shortcuts", "Готовим ярлыки"),
            Self::Kinds => t("Choosing what opens in BoltText", "Настраиваем открытие файлов"),
            Self::Command(_) => t("Setting up the command", "Настраиваем команду"),
            Self::Entry | Self::ForgetInno => t("Telling Windows", "Сообщаем Windows"),
            Self::Finish => t("Almost done", "Почти готово"),
            Self::GiveBack => t("Giving the files back", "Возвращаем файлы прежним программам"),
            Self::ForgetProgram | Self::RemoveEntry => t("Tidying up in Windows", "Убираем записи в\u{a0}Windows"),
            Self::RemoveShortcuts => t("Removing the shortcuts", "Убираем ярлыки"),
            Self::DeleteData => {
                t("Settings and drafts go to the recycle bin", "Настройки и\u{a0}черновики\u{a0}— в\u{a0}корзину")
            }
            Self::RemoveFiles => t("Removing the program", "Убираем программу"),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Plan {
    pub action: Action,
    pub folder: PathBuf,
    /// There is nothing in the folder yet. The files are written beside it, and it gets its name at the end: no half of a folder
    /// is ever seen.
    pub fresh: bool,
    pub steps: Vec<Step>,
    pub relation: Option<Relation>,
    /// The choices afterwards, and those before it if it was there.
    pub options: Options,
    pub was: Option<Options>,
    /// The version afterwards.
    pub version: Option<String>,
    pub since: Option<String>,
}

/// Somebody else keeps files in the folder, and one of them has a name that is needed.
fn is_foreign(sys: &System, folder: &Path, payload: &Payload) -> bool {
    let names: Vec<String> = sys.fs.names(folder);
    let has = |name: &str| names.iter().any(|other| other.eq_ignore_ascii_case(name));
    let needed = payload.manifest.files.iter().map(|file| file.name.as_str());
    !has(APP) && !has(RECORD) && names.iter().any(|name| !is_ours(name, None)) && needed.clone().any(has)
}

pub fn make(
    sys: &System,
    installed: Option<&Installed>,
    payload: Option<&Payload>,
    asked: &Request,
) -> Result<Plan, SetupError> {
    let was = installed.map(|installed| options_now(sys, installed));
    let there = || installed.ok_or(SetupError::NotInstalled);
    let mut plan = Plan {
        action: asked.action,
        folder: installed.map_or_else(
            || asked.folder.clone().unwrap_or_else(|| sys.paths.install.clone()),
            |installed| installed.folder.clone(),
        ),
        fresh: false,
        steps: Vec::new(),
        relation: None,
        options: asked.options,
        was,
        version: installed.and_then(|installed| installed.version.clone()),
        since: installed.and_then(|installed| installed.since.clone()),
    };
    match asked.action {
        Action::Install | Action::Repair => {
            let ours = &payload.ok_or(SetupError::NoPayload)?.manifest;
            if asked.action == Action::Repair {
                there()?;
                plan.options = was.unwrap_or_default();
            }
            if let Some(installed) = installed {
                let version = installed.version.as_deref();
                let relation = relation(version, &ours.version, installed.has_files(&ours.files));
                if relation == Relation::Newer && !asked.force_older {
                    let installed = version.unwrap_or_default().into();
                    return Err(SetupError::Newer { installed, ours: ours.version.clone() });
                }
                plan.relation = Some(relation);
            }
            plan.fresh = sys.fs.names(&plan.folder).is_empty();
            if installed.is_none() && !plan.fresh && payload.is_some_and(|p| is_foreign(sys, &plan.folder, p)) {
                return Err(SetupError::Foreign { folder: plan.folder });
            }
            plan.version = Some(ours.version.clone());
            let former_desktop = was.is_some_and(|was| was.desktop);
            let steps = [
                Some(Step::CheckSpace),
                Some(Step::StageFiles),
                (!plan.fresh).then_some(Step::CloseApp),
                (!former::scripts(sys, &plan.folder).is_empty()).then_some(Step::RunScripts),
                Some(Step::PlaceFiles),
                Some(Step::WriteRecord),
                Some(Step::StartMenu),
                (plan.options.desktop || former_desktop).then_some(Step::Desktop(plan.options.desktop)),
                Some(Step::Kinds),
                Some(Step::Command(plan.options.path)),
                Some(Step::Entry),
                former::inno(sys).is_some().then_some(Step::ForgetInno),
                Some(Step::Finish),
            ];
            plan.steps = steps.into_iter().flatten().collect();
        }
        Action::Modify => {
            let (installed, wanted) = (there()?, asked.options);
            // Those of somebody else's making have nothing to note it in. They become ours first.
            if installed.maker != Maker::Ourselves {
                return make(sys, Some(installed), payload, &Request { action: Action::Install, ..asked.clone() });
            }
            let was = was.unwrap_or_default();
            let kinds = (wanted.texts, wanted.code) != (was.texts, was.code);
            let steps = [
                (wanted.desktop != was.desktop).then_some(Step::Desktop(wanted.desktop)),
                kinds.then_some(Step::Kinds),
                (wanted.path != was.path).then_some(Step::Command(wanted.path)),
                (wanted != was).then_some(Step::WriteRecord),
                (wanted != was).then_some(Step::Finish),
            ];
            plan.steps = steps.into_iter().flatten().collect();
        }
        Action::Uninstall => {
            there()?;
            let steps = [
                Some(Step::CloseApp),
                Some(Step::GiveBack),
                Some(Step::ForgetProgram),
                Some(Step::Command(false)),
                Some(Step::RemoveShortcuts),
                Some(Step::RemoveEntry),
                asked.delete_data.then_some(Step::DeleteData),
                Some(Step::RemoveFiles),
            ];
            plan.steps = steps.into_iter().flatten().collect();
            plan.options = was.unwrap_or_default();
        }
    }
    Ok(plan)
}
