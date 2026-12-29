//! Every page with something to show, for pictures: `--offscreen --shot <file> --screen <name>`. Nothing of it is of this
//! computer.

use std::path::Path;

use bolttext_setup::{Action, Options, SetupError, plan::Step, run::Event, state::Data, version::Relation};

use super::state::{Screen, State, Trouble};

pub const SCREENS: [(&str, &str); 22] = [
    ("welcome", "the first installation"),
    ("choices", "the same with other ticks"),
    ("update", "an older BoltText is there"),
    ("same", "this BoltText is there"),
    ("saved", "a tick was changed in it"),
    ("copying", "at 43 percent"),
    ("closing", "BoltText is asked to make way"),
    ("undoing", "everything is put back"),
    ("done", "installed"),
    ("done-kept", "Windows keeps some files for another program"),
    ("repaired", "repaired"),
    ("remove", "is it to be removed?"),
    ("remove-data", "with settings and drafts"),
    ("removing", "it is being removed"),
    ("removed", "removed"),
    ("removed-data", "with settings and drafts"),
    ("still-runs", "BoltText does not end"),
    ("locked", "a file is in use"),
    ("no-space", "the disk is full"),
    ("refused", "Windows lets nobody write there"),
    ("newer", "a newer BoltText is there"),
    ("damaged", "this file is damaged"),
];

const MEGA: u64 = 1 << 20;

pub fn state(name: &str) -> Option<State> {
    let mut state = State::new(Some("0.6.0".into()), 48 * MEGA);
    let there = |state: &mut State, version: &str| {
        state.installed = Some(version.into());
        state.relation = Some(if version == "0.6.0" { Relation::Same } else { Relation::Older });
        state.data = Some(Data { bytes: 2 * MEGA, drafts: 3 });
    };
    let works = |state: &mut State, action, events: &[Event]| {
        state.begin(action);
        state.screen = Screen::Work;
        events.iter().for_each(|event| state.hear(event));
        (state.says, state.is_slow) = (state.doing(), true);
    };
    let fails = |state: &mut State, error: SetupError| {
        (state.screen, state.trouble) = (Screen::Trouble, Some(Trouble::of(&error)));
        state.back = Some(Screen::Home);
    };
    let step = |index, step| Event::Step { index, step };
    let copies = [step(1, Step::StageFiles), Event::Bytes { done: 7 * MEGA, total: 16 * MEGA }];
    let folder = Path::new("C:\\Users\\you\\AppData\\Local\\Programs\\BoltText");
    match name {
        "welcome" => {}
        "choices" => state.options = Options { code: true, path: false, desktop: true, ..state.options },
        "update" => there(&mut state, "0.5.0"),
        "same" | "saved" => {
            there(&mut state, "0.6.0");
            state.saved = name == "saved";
            state.options.desktop = state.saved;
        }
        "copying" => works(&mut state, Action::Install, &copies),
        "closing" => {
            there(&mut state, "0.5.0");
            works(
                &mut state,
                Action::Install,
                &[Event::Begin { steps: 12 }, copies[0].clone(), step(2, Step::CloseApp)],
            );
        }
        "undoing" => works(&mut state, Action::Install, &[copies[0].clone(), copies[1].clone(), Event::Undoing]),
        "done" | "done-kept" | "repaired" => {
            there(&mut state, "0.6.0");
            state.action = if name == "repaired" { Action::Repair } else { Action::Install };
            state.screen = Screen::Done;
            state.kept = if name == "done-kept" { vec![".md", ".txt"] } else { Vec::new() };
        }
        "remove" | "remove-data" => {
            there(&mut state, "0.6.0");
            (state.screen, state.delete_data) = (Screen::Ask, name == "remove-data");
        }
        "removing" => {
            there(&mut state, "0.6.0");
            works(&mut state, Action::Uninstall, &[Event::Begin { steps: 7 }, step(4, Step::RemoveShortcuts)]);
        }
        "removed" | "removed-data" => {
            state.screen = Screen::Removed;
            state.delete_data = name == "removed-data";
            state.data = (!state.delete_data).then_some(Data::default());
        }
        "still-runs" => {
            there(&mut state, "0.5.0");
            fails(&mut state, SetupError::StillRuns { names: Vec::new() });
        }
        "locked" => {
            there(&mut state, "0.5.0");
            fails(&mut state, SetupError::Locked { path: folder.join("BoltText.exe") });
        }
        "no-space" => {
            fails(&mut state, SetupError::NoSpace { need: 64 * MEGA, free: 12 * MEGA, folder: folder.into() });
        }
        "refused" => fails(&mut state, SetupError::Refused { path: folder.into() }),
        "newer" => {
            there(&mut state, "0.7.0");
            fails(&mut state, SetupError::Newer { installed: "0.7.0".into(), ours: "0.6.0".into() });
            state.back = None;
        }
        "damaged" => {
            fails(&mut state, SetupError::Damaged { reason: String::new() });
            state.back = None;
        }
        _ => return None,
    }
    Some(state)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_page_has_something_to_show() {
        for (name, _) in SCREENS {
            assert!(state(name).is_some(), "{name}");
        }
        assert!(state("nothing").is_none());
        let copying = state("copying").unwrap();
        assert_eq!((copying.progress.part * 100.0) as u32, 43);
    }
}
