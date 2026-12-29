//! What can go wrong: in words for the window, and as a number for scripts.

use std::{io, path::PathBuf};

use crate::{
    i18n::{size, t},
    say,
};

#[derive(Debug)]
pub enum SetupError {
    /// BoltText goes on running from the folder, though it was asked to end.
    StillRuns {
        names: Vec<String>,
    },
    /// Another installer is at work.
    Busy,
    /// The folder has files of somebody else under names that are needed.
    Foreign {
        folder: PathBuf,
    },
    /// Another program holds a file that has to be changed.
    Locked {
        path: PathBuf,
    },
    NoSpace {
        need: u64,
        free: u64,
        folder: PathBuf,
    },
    /// Windows lets nobody write there.
    Refused {
        path: PathBuf,
    },
    /// Any other trouble with a file.
    Disk {
        path: PathBuf,
        source: io::Error,
    },
    /// A newer BoltText is there.
    Newer {
        installed: String,
        ours: String,
    },
    /// The files in this installer are not as they were packed.
    Damaged {
        reason: String,
    },
    /// An installer without files: it was built and not packed.
    NoPayload,
    NotInstalled,
    /// A BoltText that a script once put there could not be removed.
    FormerStays {
        folder: PathBuf,
    },
    Registry {
        what: String,
        source: io::Error,
    },
    Shortcut {
        path: PathBuf,
        source: io::Error,
    },
    Cancelled,
    Other(String),
}

/// The numbers a script gets.
pub mod code {
    pub const DONE: i32 = 0;
    pub const FAILED: i32 = 1;
    pub const WORDS: i32 = 2;
    pub const STILL_RUNS: i32 = 3;
    pub const NEWER: i32 = 4;
    pub const DAMAGED: i32 = 5;
    pub const DISK: i32 = 6;
    pub const NOT_INSTALLED: i32 = 7;
    pub const LOCKED: i32 = 8;
    pub const BUSY: i32 = 9;
    pub const CANCELLED: i32 = 10;
}

impl SetupError {
    /// Trouble with a file, sorted by what Windows says about it.
    pub fn io(path: impl Into<PathBuf>, source: io::Error) -> Self {
        let path = path.into();
        match source.raw_os_error() {
            // ERROR_SHARING_VIOLATION, ERROR_LOCK_VIOLATION, ERROR_USER_MAPPED_FILE
            Some(32 | 33 | 1224) => Self::Locked { path },
            // ERROR_ACCESS_DENIED
            Some(5) => Self::Refused { path },
            // ERROR_HANDLE_DISK_FULL, ERROR_DISK_FULL
            Some(39 | 112) => Self::NoSpace { need: 0, free: 0, folder: path },
            _ => Self::Disk { path, source },
        }
    }

    pub fn code(&self) -> i32 {
        match self {
            Self::StillRuns { .. } => code::STILL_RUNS,
            Self::Busy => code::BUSY,
            Self::Locked { .. } => code::LOCKED,
            Self::NoSpace { .. } | Self::Refused { .. } | Self::Foreign { .. } | Self::Disk { .. } => code::DISK,
            Self::Newer { .. } => code::NEWER,
            Self::Damaged { .. } | Self::NoPayload => code::DAMAGED,
            Self::NotInstalled => code::NOT_INSTALLED,
            Self::Cancelled => code::CANCELLED,
            Self::FormerStays { .. } | Self::Registry { .. } | Self::Shortcut { .. } | Self::Other(_) => code::FAILED,
        }
    }

    /// What has happened, in a few words.
    pub fn title(&self) -> &'static str {
        match self {
            Self::StillRuns { .. } => t("BoltText is still running", "BoltText ещё работает"),
            Self::Busy => t("Another installation is under way", "Уже идёт другая установка"),
            Self::Foreign { .. } => t("There are other files in the folder", "В\u{a0}папке чужие файлы"),
            Self::Locked { .. } => t("A file is in use", "Файл занят"),
            Self::NoSpace { .. } => t("There is not enough room on the disk", "На\u{a0}диске не\u{a0}хватает места"),
            Self::Refused { .. } => {
                t("Windows does not let BoltText write here", "Windows не\u{a0}даёт записать файлы")
            }
            Self::Disk { .. } => t("The files could not be written", "Не\u{a0}удалось записать файлы"),
            Self::Newer { .. } => t("A newer BoltText is installed", "Уже стоит версия новее"),
            Self::Damaged { .. } | Self::NoPayload => t("This file is damaged", "Файл установки повреждён"),
            Self::NotInstalled => t("BoltText is not installed", "BoltText не\u{a0}установлен"),
            Self::FormerStays { .. } => {
                t("The older BoltText could not be removed", "Не\u{a0}удалось убрать прежний BoltText")
            }
            Self::Registry { .. } => t("Windows refused a change", "Windows не\u{a0}приняла изменение"),
            Self::Shortcut { .. } => t("The shortcut could not be made", "Не\u{a0}удалось создать ярлык"),
            Self::Cancelled => t("Stopped", "Остановлено"),
            Self::Other(_) => t("Something went wrong", "Что-то пошло не\u{a0}так"),
        }
    }

    /// What it means and what to do now.
    pub fn advice(&self) -> String {
        match self {
            Self::StillRuns { .. } => t(
                "It was asked to end and did not. Close it and try again: what you have not saved is kept.",
                "Мы попросили его закрыться, он не\u{a0}ответил. Закройте его и\u{a0}повторите: несохранённое не\u{a0}пропадёт.",
            )
            .into(),
            Self::Busy => t("Wait until it is done and try again.", "Дождитесь её конца и\u{a0}повторите.").into(),
            Self::Foreign { folder } => say!(
                "BoltText would replace some of what is in {folder}. Move these files away and try again.",
                "BoltText заменил\u{a0}бы часть того, что лежит в\u{a0}{folder}. Уберите эти файлы и\u{a0}повторите.",
                folder = folder.display(),
            ),
            Self::Locked { path } => say!(
                "Another program holds {file}, an antivirus perhaps. Wait a moment and try again.",
                "{file} держит другая программа, например антивирус. Подождите немного и\u{a0}повторите.",
                file = name(path),
            ),
            Self::NoSpace { need, free, .. } if *need > 0 => say!(
                "BoltText needs {need}, {free} are free. Make some room and try again.",
                "Нужно {need}, свободно {free}. Освободите место и\u{a0}повторите.",
                need = size(*need),
                free = size(*free),
            ),
            Self::NoSpace { .. } => t(
                "It ran full on the way. Make some room and try again.",
                "Оно закончилось во\u{a0}время записи. Освободите место и\u{a0}повторите.",
            )
            .into(),
            Self::Refused { path } => say!(
                "{file}: a program that protects folders may be in the way. Allow the installer there and try again.",
                "Речь о\u{a0}{file}. Возможно, мешает защита папок: разрешите установщику запись и\u{a0}повторите.",
                file = path.display(),
            ),
            Self::Disk { path, source } => format!("{}: {source}", path.display()),
            Self::Newer { installed, ours } => say!(
                "You have {installed}, and this file brings {ours}.",
                "У\u{a0}вас {installed}, а\u{a0}в\u{a0}этом файле {ours}.",
            ),
            Self::Damaged { .. } => t(
                "It was probably not downloaded to the end. Download it again.",
                "Скорее всего, он скачался не\u{a0}до\u{a0}конца. Скачайте его ещё раз.",
            )
            .into(),
            Self::NoPayload => t(
                "There are no files of BoltText in it. Download bolttext-setup.exe again.",
                "В\u{a0}нём нет самого BoltText. Скачайте bolttext-setup.exe ещё раз.",
            )
            .into(),
            Self::NotInstalled => {
                t("There is nothing to change or to remove.", "Менять и\u{a0}удалять здесь нечего.").into()
            }
            Self::FormerStays { folder } => say!(
                "It is in {folder}. Restart the computer and try again.",
                "Он лежит в\u{a0}{folder}. Перезагрузите компьютер и\u{a0}повторите.",
                folder = folder.display(),
            ),
            Self::Registry { what, source } => format!("{what}: {source}"),
            Self::Shortcut { path, source } => format!("{}: {source}", path.display()),
            Self::Cancelled => String::new(),
            Self::Other(text) => text.clone(),
        }
    }
}

fn name(path: &std::path::Path) -> String {
    path.file_name().map_or_else(|| path.display().to_string(), |name| name.to_string_lossy().into_owned())
}

impl std::fmt::Display for SetupError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.title())?;
        match self {
            Self::Cancelled => Ok(()),
            Self::StillRuns { names } => write!(f, ": {} ({})", self.advice(), names.join(", ")),
            Self::Damaged { reason } => write!(f, ": {} ({reason})", self.advice()),
            _ => write!(f, ": {}", self.advice()),
        }
    }
}

impl std::error::Error for SetupError {}
