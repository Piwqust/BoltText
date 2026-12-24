//! The files used lately, for the desktops and their windows for opening files: `recently-used.xbel`, one list for all
//! programs. What others wrote there stays as it is, letter by letter.

use std::path::Path;

use gpui_kit::App;

const APPLICATION: &str = "bookmark:application name=\"bolttext\"";
/// The list is written whole each time.
const LONGEST: u64 = 4 << 20;

pub fn add_to_recent(path: &Path, _: &App) {
    let list = super::base("XDG_DATA_HOME", ".local/share").join("recently-used.xbel");
    let path = path.to_path_buf();
    std::thread::spawn(move || note(&list, &path));
}

fn note(list: &Path, path: &Path) -> Option<()> {
    if path.is_dir() {
        return None;
    }
    let text = match std::fs::metadata(list) {
        Ok(meta) if meta.len() > LONGEST => return None,
        Ok(_) => std::fs::read_to_string(list).ok()?,
        Err(_) => EMPTY.into(),
    };
    let kind = match path.extension().and_then(|e| e.to_str()).unwrap_or_default().to_lowercase().as_str() {
        "md" | "markdown" | "mdown" | "mkd" | "mkdn" | "mdwn" => "text/markdown",
        _ => "text/plain",
    };
    let new = with(&text, &address(path), kind, &moment())?;
    std::fs::create_dir_all(list.parent()?).ok()?;
    bolttext_core::file::write_whole(list, new.as_bytes()).ok()
}

const EMPTY: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<xbel version=\"1.0\"\n      xmlns:bookmark=\"http://www.freedesktop.org/standards/desktop-bookmarks\"\n      xmlns:mime=\"http://www.freedesktop.org/standards/shared-mime-info\"\n>\n</xbel>\n";

/// The list with this file in it, as used now. None: this is no such list, and it is left alone.
fn with(text: &str, address: &str, kind: &str, now: &str) -> Option<String> {
    let end = text.rfind("</xbel>")?;
    if !text.contains("xmlns:bookmark=") || !text.contains("xmlns:mime=") {
        return None;
    }
    let named = format!("<bookmark href=\"{address}\"");
    // An entry of this file goes, but only if nobody else has written into it: then it is made anew.
    let mut kept = text[..end].to_string();
    if let Some(from) = text[..end].find(&named) {
        let to = from + text[from..end].find("</bookmark>")? + "</bookmark>".len();
        let entry = &text[from..to];
        if entry.matches("<bookmark:application ").count() > 1 || !entry.contains(APPLICATION) {
            return None;
        }
        let line = text[..from].rfind('\n').map_or(from, |at| if text[at..from].trim().is_empty() { at } else { from });
        kept.replace_range(line..to, "");
    }
    let kept = kept.trim_end();
    Some(format!(
        "{kept}\n  {named} added=\"{now}\" modified=\"{now}\" visited=\"{now}\">\n    <info>\n      <metadata owner=\"http://freedesktop.org\">\n        <mime:mime-type type=\"{kind}\"/>\n        <bookmark:applications>\n          <{APPLICATION} exec=\"&apos;bolttext %f&apos;\" modified=\"{now}\" count=\"1\"/>\n        </bookmark:applications>\n      </metadata>\n    </info>\n  </bookmark>\n</xbel>\n"
    ))
}

/// The file as an address, with nothing in it that XML would take for a sign.
fn address(path: &Path) -> String {
    use std::os::unix::ffi::OsStrExt as _;
    let plain = |b: u8| b.is_ascii_alphanumeric() || b"/-_.~".contains(&b);
    let bytes = path.as_os_str().as_bytes();
    bytes.iter().fold(String::from("file://"), |out, &b| {
        if plain(b) { out + &char::from(b).to_string() } else { out + &format!("%{b:02X}") }
    })
}

/// 2026-12-24T07:41:00Z
fn moment() -> String {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |t| t.as_secs());
    let seconds = now as libc::time_t;
    // SAFETY: both belong to this function.
    let utc = unsafe {
        let mut utc: libc::tm = std::mem::zeroed();
        libc::gmtime_r(&seconds, &mut utc);
        utc
    };
    let (year, month) = (utc.tm_year + 1900, utc.tm_mon + 1);
    format!("{year:04}-{month:02}-{:02}T{:02}:{:02}:{:02}Z", utc.tm_mday, utc.tm_hour, utc.tm_min, utc.tm_sec)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_is_noted_and_what_others_wrote_stays() {
        let theirs = "  <bookmark href=\"file:///a.odt\" added=\"1\" modified=\"1\" visited=\"1\">\n    <info><metadata owner=\"http://freedesktop.org\"><bookmark:applications><bookmark:application name=\"soffice\" exec=\"x\" modified=\"1\" count=\"3\"/></bookmark:applications></metadata></info>\n  </bookmark>\n";
        let text = EMPTY.replace("</xbel>", &format!("{theirs}</xbel>"));
        let one = with(&text, "file:///b.md", "text/markdown", "2").unwrap();
        assert!(
            one.contains(theirs) && one.contains("href=\"file:///b.md\" added=\"2\"") && one.ends_with("</xbel>\n")
        );
        // Again: the same entry with another time, not a second one.
        let two = with(&one, "file:///b.md", "text/markdown", "3").unwrap();
        assert_eq!((two.matches("file:///b.md").count(), two.contains("\"2\"")), (1, false), "{two}");
        assert!(two.contains(theirs) && two.len() == one.len());
        // Another program's entry of the same file is not ours to change.
        assert_eq!(with(&text, "file:///a.odt", "text/plain", "4"), None);
        assert_eq!(with("what is this", "file:///b.md", "text/plain", "4"), None);
    }

    #[test]
    fn the_list_is_made_where_there_is_none() {
        let dir = tempfile::tempdir().unwrap();
        let list = dir.path().join("share/recently-used.xbel");
        note(&list, &dir.path().join("заметка & \"план\".md")).unwrap();
        let text = std::fs::read_to_string(list).unwrap();
        assert!(text.contains("%26%20%22") && text.contains("text/markdown"), "{text}");
        assert!(moment().len() == 20 && moment().starts_with("20"));
    }
}
