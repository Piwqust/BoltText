//! The kinds of files that open in BoltText, as `packaging/windows/types.txt` lists them. Every ending is a kind of its own,
//! for the sake of its icon. Until 0.4 there were only whole kinds (`BoltText.Markdown`), and Windows still asks for those where
//! somebody has chosen BoltText by hand, so they stay.
//!
//! What opened an ending before is written down under `Software\BoltText\Before` and gets it back later, unless somebody has
//! given it to a third program since: then it is none of our business any more.

use std::{io, path::Path};

use crate::{
    reg::{Reg, Root, Value},
    state::Options,
};

/// A line of `types.txt`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Kind {
    /// `Markdown`, and its title for people.
    whole: String,
    title: String,
    /// The number of its icon in the program.
    icon: String,
    /// `.md` and the number of its icon.
    endings: Vec<(String, String)>,
}

const OURS: &str = "BoltText.";
const CAPABILITIES: &str = "BoltText\\Capabilities";
const APPLICATION: &str = "Applications\\BoltText.exe";
const APP_PATH: &str = "Microsoft\\Windows\\CurrentVersion\\App Paths\\BoltText.exe";

pub fn read(list: &str) -> Vec<Kind> {
    let numbered = |word: &str| {
        let (name, icon) = word.split_once(':').unwrap_or((word, ""));
        (name.to_string(), icon.to_string())
    };
    let lines = list.lines().map(str::trim).filter(|line| !line.is_empty() && !line.starts_with('#'));
    lines
        .filter_map(|line| {
            let mut parts = line.splitn(3, '|');
            let ((whole, icon), title, endings) = (numbered(parts.next()?), parts.next()?.into(), parts.next()?);
            let endings = endings.split_whitespace().map(numbered).filter(|(ending, _)| ending.starts_with('.'));
            Some(Kind { whole, title, icon, endings: endings.collect() })
        })
        .collect()
}

impl Kind {
    fn is_wanted(&self, options: &Options) -> bool {
        if matches!(self.whole.as_str(), "Markdown" | "Text") { options.texts } else { options.code }
    }
}

/// Where what opened a kind of file before BoltText is written down.
fn before(root: &Root) -> String {
    root.at("BoltText\\Before")
}

/// What opens an ending now, if somebody has said so.
fn opener(root: &Root, reg: &dyn Reg, ending: &str) -> Option<Value> {
    reg.value(&root.classes(ending), "")
}

fn is_ours(opener: Option<&Value>) -> bool {
    opener.and_then(Value::text).is_some_and(|name| name.starts_with(OURS))
}

/// Tells Windows of all kinds, and has those that are wanted open in BoltText.
///
/// `was`: the choices so far, if this is only a newer BoltText over an older one. Then an ending that somebody has given to
/// another program since stays there. Without it everything that is wanted is taken.
pub fn put(
    root: &Root,
    reg: &dyn Reg,
    kinds: &[Kind],
    program: &Path,
    wanted: &Options,
    was: Option<&Options>,
) -> io::Result<()> {
    let taken_away = |kind: &Kind, ending: &str| {
        let ours_so_far = was.is_some_and(|was| kind.is_wanted(was)) && reg.value(&before(root), ending).is_some();
        ours_so_far && !is_ours(opener(root, reg, ending).as_ref())
    };
    let left: Vec<(String, Option<Value>)> = kinds
        .iter()
        .flat_map(|kind| kind.endings.iter().map(move |(ending, _)| (kind, ending)))
        .filter(|(kind, ending)| kind.is_wanted(wanted) && taken_away(kind, ending))
        .map(|(_, ending)| (ending.clone(), reg.value(&before(root), ending)))
        .collect();
    // The last BoltText may have taken more than is wanted now.
    give_back(root, reg)?;
    let program = program.display();
    let put_kind = |name: &str, title: &str, icon: &str| {
        reg.set(&root.classes(name), "", title)?;
        reg.set(&root.classes(&format!("{name}\\DefaultIcon")), "", &format!("{program},-{icon}"))?;
        reg.set(&root.classes(&format!("{name}\\shell\\open\\command")), "", &format!("\"{program}\" \"%1\""))
    };
    for kind in kinds {
        let whole = format!("{OURS}{}", kind.whole);
        put_kind(&whole, &kind.title, &kind.icon)?;
        for (ending, icon) in &kind.endings {
            let (name, with) = (format!("BoltText{ending}"), root.classes(&format!("{ending}\\OpenWithProgids")));
            reg.delete_value(&with, &whole)?;
            put_kind(&name, &kind.title, icon)?;
            reg.set(&root.classes(&format!("{APPLICATION}\\SupportedTypes")), ending, "")?;
            reg.set(&root.at(&format!("{CAPABILITIES}\\FileAssociations")), ending, &name)?;
            reg.set(&with, &name, "")?;
            if let Some((_, first)) = left.iter().find(|(left, _)| left == ending) {
                let first = first.clone().unwrap_or(Value::Text(String::new()));
                reg.set_value(&before(root), ending, &first)?;
            } else if kind.is_wanted(wanted) {
                let now = opener(root, reg, ending).filter(|now| !is_ours(Some(now)));
                reg.set_value(&before(root), ending, &now.unwrap_or(Value::Text(String::new())))?;
                reg.set(&root.classes(ending), "", &name)?;
            }
        }
    }
    Ok(())
}

/// What Windows knows of the program itself.
pub fn put_program(root: &Root, reg: &dyn Reg, program: &Path) -> io::Result<()> {
    let (application, capabilities) = (root.classes(APPLICATION), root.at(CAPABILITIES));
    let program = program.display().to_string();
    reg.set(&application, "FriendlyAppName", "BoltText")?;
    reg.set(&format!("{application}\\shell\\open\\command"), "", &format!("\"{program}\" \"%1\""))?;
    reg.set(&capabilities, "ApplicationName", "BoltText")?;
    reg.set(&capabilities, "ApplicationDescription", "An editor for Markdown and any other text")?;
    reg.set(&capabilities, "ApplicationIcon", &format!("{program},0"))?;
    reg.set(&root.at("RegisteredApplications"), "BoltText", &capabilities)?;
    reg.set(&root.at(APP_PATH), "", &program)
}

/// Every ending goes back to what opened it before, unless somebody has chosen something else since.
pub fn give_back(root: &Root, reg: &dyn Reg) -> io::Result<()> {
    let before = before(root);
    for ending in reg.names(&before) {
        if is_ours(opener(root, reg, &ending).as_ref()) {
            match reg.value(&before, &ending) {
                Some(first) if first.text().is_some_and(|name| !name.is_empty()) => {
                    reg.set_value(&root.classes(&ending), "", &first)?;
                }
                // Empty is not the same as none: none lets the program of the whole computer through.
                _ => reg.delete_value(&root.classes(&ending), "")?,
            }
        }
    }
    reg.delete_tree(&before)
}

/// Windows forgets these kinds. What was made for BoltText goes, unless somebody else has written into it since.
pub fn forget(root: &Root, reg: &dyn Reg, kinds: &[Kind]) -> io::Result<()> {
    for kind in kinds {
        let whole = format!("{OURS}{}", kind.whole);
        kind.endings.iter().try_for_each(|(ending, _)| forget_ending(root, reg, &whole, ending))?;
        reg.delete_tree(&root.classes(&whole))?;
    }
    Ok(())
}

fn forget_ending(root: &Root, reg: &dyn Reg, whole: &str, ending: &str) -> io::Result<()> {
    let (key, name) = (root.classes(ending), format!("BoltText{ending}"));
    let with = format!("{key}\\OpenWithProgids");
    reg.delete_value(&with, whole)?;
    reg.delete_value(&with, &name)?;
    reg.delete_if_empty(&with)?;
    reg.delete_if_empty(&key)?;
    reg.delete_tree(&root.classes(&name))
}

/// The endings an older BoltText knew and this one does not.
pub fn forget_former(root: &Root, reg: &dyn Reg, former: &[Kind], now: &[Kind]) -> io::Result<()> {
    let known = |ending: &str| now.iter().flat_map(|kind| &kind.endings).any(|(other, _)| other == ending);
    for kind in former {
        for (ending, _) in kind.endings.iter().filter(|(ending, _)| !known(ending)) {
            forget_ending(root, reg, &format!("{OURS}{}", kind.whole), ending)?;
            reg.delete_value(&root.classes(&format!("{APPLICATION}\\SupportedTypes")), ending)?;
            reg.delete_value(&root.at(&format!("{CAPABILITIES}\\FileAssociations")), ending)?;
        }
    }
    Ok(())
}

/// Windows forgets the program itself.
pub fn forget_program(root: &Root, reg: &dyn Reg) -> io::Result<()> {
    reg.delete_tree(&root.classes(APPLICATION))?;
    reg.delete_tree(&root.at("BoltText"))?;
    reg.delete_value(&root.at("RegisteredApplications"), "BoltText")?;
    reg.delete_tree(&root.at(APP_PATH))
}

/// The choices as the registry shows them, where nothing else tells.
pub fn choices(root: &Root) -> (bool, bool) {
    let taken = |ending| root.reg().value(&before(root), ending).is_some();
    (taken(".md") || taken(".txt"), taken(".rs") || taken(".json"))
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::reg::MemReg;

    const LIST: &str = "# a word before\n\nMarkdown:101|Markdown|.md:101 .mdx:102\nCode:235|Source code|.rs:155\n";
    const PROGRAM: &str = "C:\\P\\BoltText.exe";

    fn wanted(texts: bool, code: bool) -> Options {
        Options { texts, code, ..Options::default() }
    }

    fn put_all(root: &Root, kinds: &[Kind], wanted: Options, was: Option<Options>) {
        put(root, root.reg(), kinds, Path::new(PROGRAM), &wanted, was.as_ref()).unwrap();
    }

    fn opens(root: &Root, ending: &str) -> Option<String> {
        root.reg().text(&root.classes(ending), "")
    }

    #[test]
    fn the_list_is_read() {
        let kinds = read(LIST);
        assert_eq!(kinds.len(), 2);
        assert_eq!((kinds[0].whole.as_str(), kinds[0].icon.as_str()), ("Markdown", "101"));
        assert_eq!(kinds[0].endings, [(".md".into(), "101".into()), (".mdx".into(), "102".into())]);
        // That of BoltText 0.4 knew no icons.
        assert_eq!(read("Text|Text|.txt .log")[0].endings[1], (".log".into(), String::new()));
        let ours = read(include_str!("../../../packaging/windows/types.txt"));
        assert_eq!(ours.len(), 4);
        assert!(ours.iter().map(|kind| kind.endings.len()).sum::<usize>() > 130);
        assert!(ours.iter().all(|kind| kind.endings.iter().all(|(_, icon)| icon.parse::<u16>().is_ok())));
    }

    #[test]
    fn every_ending_is_a_kind_with_its_icon() {
        let root = Root::new(None, Arc::new(MemReg::new()));
        put_all(&root, &read(LIST), wanted(true, false), None);
        let reg = root.reg();
        assert_eq!(opens(&root, ".md").as_deref(), Some("BoltText.md"));
        assert_eq!(opens(&root, ".rs"), None, "not wanted");
        for (name, icon) in
            [("BoltText.mdx", 102), ("BoltText.rs", 155), ("BoltText.Markdown", 101), ("BoltText.Code", 235)]
        {
            let at = |key: &str| reg.text(&root.classes(&format!("{name}{key}")), "").unwrap();
            assert_eq!(at("\\DefaultIcon"), format!("{PROGRAM},-{icon}"));
            assert_eq!(at("\\shell\\open\\command"), format!("\"{PROGRAM}\" \"%1\""));
        }
        // It is offered for all of them.
        assert!(reg.value(&root.classes(".rs\\OpenWithProgids"), "BoltText.rs").is_some());
        assert_eq!(reg.text(&root.at("BoltText\\Capabilities\\FileAssociations"), ".rs").unwrap(), "BoltText.rs");
    }

    #[test]
    fn what_opened_a_kind_before_gets_it_back() {
        let root = Root::new(None, Arc::new(MemReg::new()));
        let (reg, kinds) = (root.reg(), read(LIST));
        // One that Windows writes with a variable in it.
        let first = Value::expand("%WHO%.md");
        reg.set_value(&root.classes(".md"), "", &first).unwrap();
        put_all(&root, &kinds, wanted(true, true), None);
        put_all(&root, &kinds, wanted(true, true), Some(wanted(true, true)));
        assert_eq!(opens(&root, ".md").as_deref(), Some("BoltText.md"));
        put_all(&root, &kinds, wanted(true, false), Some(wanted(true, true)));
        assert_eq!(opens(&root, ".rs"), None, "not wanted any more");
        put_all(&root, &kinds, wanted(false, false), Some(wanted(true, false)));
        assert_eq!(reg.value(&root.classes(".md"), ""), Some(first));
    }

    #[test]
    fn a_newer_bolttext_does_not_fight_for_a_kind() {
        let root = Root::new(None, Arc::new(MemReg::new()));
        let (reg, kinds, both) = (root.reg(), read(LIST), wanted(true, true));
        reg.set(&root.classes(".md"), "", "first.editor").unwrap();
        put_all(&root, &kinds, both, None);
        reg.set(&root.classes(".md"), "", "third.editor").unwrap();
        // However often it comes.
        for _ in 0..2 {
            put_all(&root, &kinds, both, Some(both));
            assert_eq!(opens(&root, ".md").as_deref(), Some("third.editor"));
            assert_eq!(opens(&root, ".mdx").as_deref(), Some("BoltText.mdx"));
        }
        // An ending that is new in it is taken all the same.
        let more = read("Markdown:101|Markdown|.md:101 .mdx:102 .qmd:104\nCode:235|Source code|.rs:155");
        put_all(&root, &more, both, Some(both));
        assert_eq!(opens(&root, ".qmd").as_deref(), Some("BoltText.qmd"));
        // Whoever asks for it anew gets it.
        put_all(&root, &kinds, both, Some(wanted(false, true)));
        assert_eq!(opens(&root, ".md").as_deref(), Some("BoltText.md"));
        give_back(&root, reg).unwrap();
        assert_eq!(opens(&root, ".md").as_deref(), Some("third.editor"));
    }

    #[test]
    fn nothing_is_left_of_it() {
        let reg = Arc::new(MemReg::new());
        let (root, kinds) = (Root::new(None, reg.clone()), read(LIST));
        for key in ["RegisteredApplications", "Classes\\Applications", "Microsoft\\Windows\\CurrentVersion\\App Paths"]
        {
            reg.create_key(&root.at(key)).unwrap();
        }
        reg.set(&root.classes(".rs\\OpenWithProgids"), "somebody.else", "").unwrap();
        let before = reg.dump();
        put_all(&root, &kinds, wanted(true, true), None);
        put_program(&root, root.reg(), Path::new(PROGRAM)).unwrap();
        // One more kind, which the next version does not know.
        let fewer = read("Markdown:101|Markdown|.md:101\nCode:235|Source code|.rs:155");
        give_back(&root, root.reg()).unwrap();
        forget_former(&root, root.reg(), &kinds, &fewer).unwrap();
        assert!(!reg.exists(&root.classes(".mdx")) && !reg.exists(&root.classes("BoltText.mdx")));
        forget(&root, root.reg(), &fewer).unwrap();
        forget_program(&root, root.reg()).unwrap();
        assert_eq!(reg.dump(), before);
    }
}
