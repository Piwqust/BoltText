//! Which of two versions is the newer one.

use std::cmp::Ordering;

/// How the BoltText that is there stands to the one in this installer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Relation {
    /// The very same files.
    Same,
    /// Another build of the same version, or one that does not say what it is.
    Other,
    Older,
    Newer,
}

/// The numbers of "0.5.0". What comes after them, as in "0.6.0-beta", does not count.
fn numbers(version: &str) -> Vec<u64> {
    let core = version.trim().split(['-', '+']).next().unwrap_or_default();
    core.split('.').map(|number| number.trim().parse().unwrap_or(0)).collect()
}

fn compare(a: &str, b: &str) -> Ordering {
    let (mut a, mut b) = (numbers(a), numbers(b));
    let length = a.len().max(b.len());
    a.resize(length, 0);
    b.resize(length, 0);
    a.cmp(&b)
}

/// `same_files`: what is there was made of the files this installer brings.
pub fn relation(installed: Option<&str>, ours: &str, same_files: bool) -> Relation {
    match installed.map(|installed| compare(installed, ours)) {
        Some(Ordering::Less) => Relation::Older,
        Some(Ordering::Greater) => Relation::Newer,
        Some(Ordering::Equal) if same_files => Relation::Same,
        _ => Relation::Other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_numbers_decide() {
        assert_eq!(relation(Some("0.4.9"), "0.5.0", false), Relation::Older);
        assert_eq!(relation(Some("0.10.0"), "0.9.3", false), Relation::Newer);
        assert_eq!(relation(Some("0.5"), "0.5.0", true), Relation::Same);
        assert_eq!(relation(Some("0.5.0"), "0.5.0", false), Relation::Other, "built again");
        assert_eq!(relation(None, "0.5.0", false), Relation::Other);
    }
}
