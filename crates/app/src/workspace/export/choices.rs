//! What was chosen in the dialog of export the last time: `export.json` beside the settings.

use std::path::Path;

use letterpin_core::html::{Contents, Letters, Look, Page, Paper, Running};
use serde::{Deserialize, Serialize};

use crate::i18n::t;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Sheet {
    A3,
    #[default]
    A4,
    A5,
    Letter,
    Legal,
    Tabloid,
    Own,
}

impl Sheet {
    pub const ALL: [Self; 7] = [Self::A4, Self::A5, Self::A3, Self::Letter, Self::Legal, Self::Tabloid, Self::Own];

    pub fn title(self) -> &'static str {
        match self {
            Self::A3 => "A3",
            Self::A4 => "A4",
            Self::A5 => "A5",
            Self::Letter => "US Letter",
            Self::Legal => "US Legal",
            Self::Tabloid => "Tabloid",
            Self::Own => t("Own size", "Свой размер"),
        }
    }

    /// Millimetres.
    fn size(self) -> Option<(f32, f32)> {
        Some(match self {
            Self::A3 => (297.0, 420.0),
            Self::A4 => (210.0, 297.0),
            Self::A5 => (148.0, 210.0),
            Self::Letter => (215.9, 279.4),
            Self::Legal => (215.9, 355.6),
            Self::Tabloid => (279.4, 431.8),
            Self::Own => return None,
        })
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Style {
    #[default]
    Plain,
    Book,
    Compact,
}

impl Style {
    pub const ALL: [Self; 3] = [Self::Plain, Self::Book, Self::Compact];

    pub fn title(self) -> &'static str {
        match self {
            Self::Plain => t("Plain", "Обычный"),
            Self::Book => t("Book", "Книжный"),
            Self::Compact => t("Compact", "Плотный"),
        }
    }

    fn look(self) -> Look {
        match self {
            Self::Plain => Look::Plain,
            Self::Book => Look::Book,
            Self::Compact => Look::Compact,
        }
    }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Choices {
    pub sheet: Sheet,
    pub width: f32,
    pub height: f32,
    pub landscape: bool,
    /// Millimetres: top, right, bottom, left.
    pub margins: [f32; 4],

    pub style: Style,
    pub follows_dark: bool,
    /// The three below count.
    pub own_letters: bool,
    pub font: String,
    pub font_size: f32,
    pub line_height: f32,
    pub numbers: bool,
    pub front_matter: bool,
    pub breaks: bool,
    pub pictures_inside: bool,

    pub header: [String; 3],
    pub footer: [String; 3],
    pub running_size: f32,
    pub running_line: bool,

    /// Nothing: in the language of the interface.
    pub contents_title: Option<String>,
    pub contents_first_level: bool,
    /// The last format Pandoc wrote.
    pub other: String,
}

impl Default for Choices {
    fn default() -> Self {
        Self {
            sheet: Sheet::A4,
            width: 210.0,
            height: 297.0,
            landscape: false,
            margins: [20.0, 15.0, 20.0, 15.0],
            style: Style::Plain,
            follows_dark: true,
            own_letters: false,
            font: String::new(),
            font_size: 15.0,
            line_height: 1.6,
            numbers: false,
            front_matter: false,
            breaks: true,
            pictures_inside: true,
            header: Default::default(),
            footer: Default::default(),
            running_size: 11.0,
            running_line: false,
            contents_title: None,
            contents_first_level: true,
            other: "docx".into(),
        }
    }
}

impl Choices {
    pub fn load(folder: &Path) -> Self {
        let read = std::fs::read(folder.join("export.json")).ok();
        let mut this: Self = read.and_then(|text| serde_json::from_slice(&text).ok()).unwrap_or_default();
        // A file written by hand may hold anything.
        this.width = this.width.clamp(50.0, 2000.0);
        this.height = this.height.clamp(50.0, 2000.0);
        this.margins = this.margins.map(|m| m.clamp(0.0, 100.0));
        this.font_size = this.font_size.clamp(8.0, 32.0);
        this.line_height = this.line_height.clamp(1.0, 2.5);
        this.running_size = this.running_size.clamp(7.0, 20.0);
        this
    }

    pub fn save(&self, folder: &Path) {
        if let Ok(text) = serde_json::to_vec_pretty(self) {
            let _ = std::fs::create_dir_all(folder);
            let _ = letterpin_core::file::write_whole(&folder.join("export.json"), &text);
        }
    }

    pub fn contents(&self) -> Contents {
        let title = self.contents_title.clone().unwrap_or_else(|| t("Contents", "Содержание").into());
        Contents { title, first_level: self.contents_first_level }
    }

    fn paper(&self, sized: bool) -> Paper {
        let (width, height) = self.sheet.size().unwrap_or((self.width, self.height));
        let size = if self.landscape { (height, width) } else { (width, height) };
        // Margins that eat up the sheet leave nothing to write on.
        let mut margins = self.margins;
        for (a, b, whole) in [(0, 2, size.1), (1, 3, size.0)] {
            let most = whole - 20.0;
            if sized && margins[a] + margins[b] > most {
                let share = most / (margins[a] + margins[b]);
                (margins[a], margins[b]) = (margins[a] * share, margins[b] * share);
            }
        }
        let running =
            |parts: &[String; 3]| Running { parts: parts.clone(), size: self.running_size, line: self.running_line };
        Paper { size: sized.then_some(size), margins, header: running(&self.header), footer: running(&self.footer) }
    }

    pub fn page(&self, title: String, css: String, what: super::What) -> Page {
        let letters = self.own_letters.then(|| Letters {
            font: self.font.clone(),
            size: self.font_size,
            line_height: self.line_height,
        });
        Page {
            title,
            look: self.style.look(),
            // Paper is white.
            follows_dark: self.follows_dark && what == super::What::Html,
            letters,
            css,
            paper: match what {
                super::What::Pdf => Some(self.paper(true)),
                super::What::Print => Some(self.paper(false)),
                _ => None,
            },
            date: crate::win::run::today(),
            print_at_once: what == super::What::Print,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{super::What, *};

    #[test]
    fn choices_are_kept_and_a_broken_file_does_no_harm() {
        let dir = tempfile::tempdir().unwrap();
        let chosen = Choices { sheet: Sheet::A5, margins: [1.0, 2.0, 3.0, 4.0], ..Choices::default() };
        chosen.save(dir.path());
        assert_eq!(Choices::load(dir.path()), chosen);
        std::fs::write(dir.path().join("export.json"), r#"{ "font_size": 900, "style": "book" }"#).unwrap();
        let read = Choices::load(dir.path());
        assert_eq!((read.font_size, read.style, read.sheet), (32.0, Style::Book, Sheet::A4));
        std::fs::write(dir.path().join("export.json"), "{ broken").unwrap();
        assert_eq!(Choices::load(dir.path()), Choices::default());
    }

    #[test]
    fn a_sheet_turns_and_keeps_room_for_the_text() {
        let mut choices = Choices { landscape: true, ..Choices::default() };
        let paper = |choices: &Choices, what| choices.page("x".into(), String::new(), what).paper;
        assert_eq!(paper(&choices, What::Pdf).unwrap().size, Some((297.0, 210.0)));
        assert_eq!(paper(&choices, What::Print).unwrap().size, None);
        assert_eq!(paper(&choices, What::Html), None);
        (choices.sheet, choices.landscape, choices.margins) = (Sheet::A5, false, [100.0; 4]);
        let made = paper(&choices, What::Pdf).unwrap();
        assert!(made.margins[1] + made.margins[3] <= 128.1 && made.margins[0] == 95.0, "{:?}", made.margins);
        // Paper is never dark.
        assert!(!choices.page("x".into(), String::new(), What::Pdf).follows_dark);
        assert!(choices.page("x".into(), String::new(), What::Html).follows_dark);
    }
}
