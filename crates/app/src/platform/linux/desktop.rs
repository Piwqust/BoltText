//! What the desktop knows about programs: `.desktop` files, who opens what, and what starts when somebody signs in.

use std::{
    path::{Path, PathBuf},
    process::Command,
    time::Duration,
};

use gpui_kit::App;

use super::super::run::{self, Browser};

const OURS: &str = "bolttext.desktop";

/// The file that describes a program.
fn entry(name: &str) -> Option<PathBuf> {
    let shared = std::env::var_os("XDG_DATA_DIRS").filter(|v| !v.is_empty());
    let shared = shared.unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    let folders = [super::base("XDG_DATA_HOME", ".local/share")].into_iter().chain(std::env::split_paths(&shared));
    folders.map(|folder| folder.join("applications").join(name)).find(|file| file.is_file())
}

/// A line of its main part: `Exec=…`.
fn value<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    let main = text.split_once("[Desktop Entry]")?.1;
    let main = main.split("\n[").next().unwrap_or(main);
    main.lines().find_map(|line| line.trim_end().strip_prefix(key)?.strip_prefix('=')).map(str::trim)
}

/// The words of `Exec`, with `%u` where an address goes.
fn words(exec: &str) -> Vec<String> {
    let (mut words, mut word, mut quoted, mut begun) = (Vec::new(), String::new(), false, false);
    // Two kinds of backslash lie over each other: that of every value of such a file, and that of a quoted word.
    let exec = exec.replace("\\\\", "\\");
    let mut letters = exec.chars();
    while let Some(letter) = letters.next() {
        match letter {
            '"' => (quoted, begun) = (!quoted, true),
            '\\' if quoted => word.extend(letters.next()),
            ' ' if !quoted => {
                if begun || !word.is_empty() {
                    words.push(std::mem::take(&mut word));
                }
                begun = false;
            }
            letter => word.push(letter),
        }
    }
    if begun || !word.is_empty() {
        words.push(word);
    }
    let words = words.into_iter().filter(|w| !matches!(w.as_str(), "%i" | "%c" | "%k"));
    let mut words: Vec<String> = words
        .map(|w| if matches!(w.as_str(), "%U" | "%f" | "%F") { "%u".into() } else { w.replace("%%", "%") })
        .collect();
    if !words.iter().any(|word| word.contains("%u")) {
        words.push("%u".into());
    }
    words
}

/// A path as one word of `Exec`, with both kinds of backslash.
fn quoted(path: &Path) -> String {
    let mut out = String::from("\"");
    for letter in path.to_string_lossy().chars() {
        match letter {
            '"' | '`' | '$' | '\\' => out.extend(['\\', letter]),
            '%' => out.push_str("%%"),
            letter => out.push(letter),
        }
    }
    out.replace('\\', "\\\\") + "\""
}

/// The program that opens addresses, by the desktop's own word.
pub fn web_browser() -> Option<Browser> {
    let mut asking = Command::new("xdg-mime");
    asking.args(["query", "default", "x-scheme-handler/https"]);
    let said = run::unseen(&mut asking, b"", Duration::from_secs(5)).ok()?;
    let name = String::from_utf8_lossy(&said.output).trim().to_string();
    // BoltText does not open addresses, but somebody may have said so.
    let file = entry(&name).filter(|_| !name.is_empty() && name != OURS)?;
    let text = std::fs::read_to_string(file).ok()?;
    let words = words(value(&text, "Exec")?);
    // It need not say where the program is; a snap has to be known by its path.
    let program = words.first()?.clone();
    let place = run::folders().into_iter().map(|folder| folder.join(&program)).find(|p| p.is_file());
    let first = place.map_or(program, |place| place.to_string_lossy().into_owned());
    Some(Browser(std::iter::once(first).chain(words.into_iter().skip(1)).collect()))
}

/// Whether the desktop knows BoltText: an AppImage that was only downloaded is no program for it.
pub fn can_be_default() -> bool {
    entry(OURS).is_some()
}

/// Makes BoltText the program for the kinds of text that its package names.
pub fn be_default(_: &mut App) -> bool {
    let Some(text) = entry(OURS).and_then(|file| std::fs::read_to_string(file).ok()) else { return false };
    let kinds: Vec<&str> = value(&text, "MimeType").unwrap_or_default().split(';').filter(|k| !k.is_empty()).collect();
    let mut order = Command::new("xdg-mime");
    order.args(["default", OURS]).args(kinds);
    run::unseen(&mut order, b"", Duration::from_secs(10)).is_ok_and(|ended| ended.good)
}

/// What is started when the person signs in.
fn autostart() -> PathBuf {
    super::base("XDG_CONFIG_HOME", ".config").join("autostart").join(OURS)
}

pub fn starts_at_login() -> bool {
    std::fs::read_to_string(autostart()).is_ok_and(|text| value(&text, "Hidden") != Some("true"))
}

pub fn start_at_login(on: bool) -> bool {
    let file = autostart();
    if !on {
        return std::fs::remove_file(file).is_ok();
    }
    // An AppImage is mounted anew at every start; the file itself stays where it is.
    let program = std::env::var_os("APPIMAGE").map(PathBuf::from).or_else(|| std::env::current_exe().ok());
    let Some(program) = program else { return false };
    let text = format!(
        "[Desktop Entry]\nType=Application\nName=BoltText\nExec={} --ready\nIcon=bolttext\nTerminal=false\nNoDisplay=true\n",
        quoted(&program)
    );
    let _ = std::fs::create_dir_all(file.parent().expect("it lies in a folder"));
    std::fs::write(file, text).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_words_of_a_program_are_found() {
        let text = "[Desktop Entry]\nName=Browser\nExec=\"/opt/my browser/run\" --new-window %U\nTerminal=false\n\n[Desktop Action private]\nExec=x --private\n";
        assert_eq!(words(value(text, "Exec").unwrap()), ["/opt/my browser/run", "--new-window", "%u"]);
        assert_eq!(value(text, "Hidden"), None);
        // A Flatpak: what stands around the address belongs to it.
        let flatpak = "/usr/bin/flatpak run --file-forwarding org.mozilla.firefox @@u %u @@";
        assert_eq!(words(flatpak)[2..], ["--file-forwarding", "org.mozilla.firefox", "@@u", "%u", "@@"]);
        assert_eq!(words("firefox"), ["firefox", "%u"]);
        assert_eq!(words(r#"sh -c "a \\"b\\" 100%%""#), ["sh", "-c", r#"a "b" 100%"#, "%u"]);
    }

    #[test]
    fn a_path_is_one_word() {
        let path = Path::new(r#"/home/ann/my "best" $apps/100%/a\b"#);
        assert_eq!(words(&quoted(path))[0], path.to_str().unwrap());
    }
}
