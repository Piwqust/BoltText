//! The window with a hand on it: real keys and real files, on a folder that stands for the computer.

use std::{path::Path, time::Duration};

use bolttext_setup::{payload::pack, state::detect, sys::fake};
use gpui_kit::{Entity, TestAppContext, VisualTestContext, test::TestWindowExt as _};

use super::*;

fn open(launch: Launch, cx: &mut TestAppContext) -> (Entity<SetupView>, &mut VisualTestContext) {
    // The work is done on a thread of its own.
    cx.executor().allow_parking();
    cx.update(gpui_kit::init);
    cx.add_window_view(|window, cx| SetupView::new(launch, window, cx))
}

/// One picture later. Whether anything asks for another one.
fn frame(cx: &mut VisualTestContext, milliseconds: u64) -> bool {
    cx.executor().advance_clock(Duration::from_millis(milliseconds));
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.simulate_next_frame(cx);
        window.render_frame(cx);
        window.simulate_next_frame(cx) > 0
    })
}

fn until(view: &Entity<SetupView>, screen: Screen, cx: &mut VisualTestContext) {
    let begin = Instant::now();
    while view.read_with(cx, |view, _| view.state.screen != screen || view.works) {
        assert!(begin.elapsed() < Duration::from_secs(60), "{screen:?} does not come");
        std::thread::sleep(Duration::from_millis(1));
        frame(cx, 16);
    }
    // Whatever was on its way has come to its place.
    (0..100).for_each(|_| _ = frame(cx, 16));
}

/// An installer of this version on a computer in this folder.
fn launch(folder: &Path, version: &str) -> Launch {
    let file = |name: &str, text: &str| {
        std::fs::write(folder.join(name), text).unwrap();
        (name.to_string(), folder.join(name))
    };
    let types = "Markdown:101|Markdown|.md:101\nCode:235|Source code|.rs:155\n";
    let files = [file("BoltText.exe", version), file("types.txt", types)];
    let (_, plain) = file("plain.exe", "an installer");
    let setup = folder.join(format!("setup {version}.exe"));
    pack(&plain, &files, version, &setup, 1).unwrap();
    let mut sys = fake::folder(&folder.join("computer"), None, None).unwrap();
    let payload = Payload::open(&setup).unwrap();
    sys.paths.setup = setup;
    Launch { sys: Some(sys), payload, ..Launch::default() }
}

#[gpui_kit::test]
fn every_page_comes_to_rest(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    cx.update(gpui_kit::init);
    for (name, _) in SCREENS {
        let launch = Launch { screen: Some(name.into()), ..Launch::default() };
        let (_, cx) = cx.add_window_view(|window, cx| SetupView::new(launch, window, cx));
        (0..200).for_each(|_| _ = frame(cx, 16));
        assert!(!frame(cx, 16), "{name} goes on asking for pictures");
    }
}

/// Enter does what most people want: it installs, brings the newer one, and opens BoltText at the end.
#[gpui_kit::test]
fn it_can_be_done_with_the_keys(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let first = launch(folder.path(), "0.6.0");
    let sys = first.sys.clone().unwrap();
    let (view, cx) = open(first, cx);
    frame(cx, 16);
    // The second tick: code, data and settings.
    cx.simulate_keystrokes("tab tab space");
    assert!(view.read_with(cx, |view, _| view.state.options.code));
    cx.simulate_keystrokes("shift-tab space");
    assert!(view.read_with(cx, |view, _| !view.state.options.texts));
    // Somewhere else than on the ticks.
    cx.simulate_keystrokes("tab tab tab tab enter");
    until(&view, Screen::Done, cx);
    let opens = |ending: &str| sys.reg().text(&sys.root.classes(ending), "");
    let reads = || fake::folder(&folder.path().join("computer"), None, None).unwrap();
    assert_eq!((opens(".rs").as_deref(), opens(".md")), (Some("BoltText.rs"), None));
    assert_eq!(detect(&reads()).unwrap().version.as_deref(), Some("0.6.0"));
    assert_eq!(view.read_with(cx, |view, _| view.stage.percent()), 100);

    let (view, cx) = open(launch(folder.path(), "0.7.0"), cx);
    frame(cx, 16);
    assert!(view.read_with(cx, |view, _| view.state.options.code && !view.state.options.texts), "as it was chosen");
    cx.simulate_keystrokes("enter");
    until(&view, Screen::Done, cx);
    assert_eq!(detect(&reads()).unwrap().version.as_deref(), Some("0.7.0"));
    cx.simulate_keystrokes("enter");
    let started = std::fs::read_to_string(folder.path().join("computer/started.txt")).unwrap();
    assert!(started.ends_with("BoltText.exe\t\n"), "{started}");
}

/// In the BoltText that is there a tick counts at once. Removing it is asked about, and Escape goes back.
#[gpui_kit::test]
fn what_is_there_can_be_changed_and_removed(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let there = launch(folder.path(), "0.6.0");
    let sys = there.sys.clone().unwrap();
    let asked = Request::new(Action::Install, bolttext_setup::Options::default());
    perform(&sys, there.payload.as_ref(), &asked, &mut |_| {}).unwrap();
    std::fs::create_dir_all(sys.paths.data.join("drafts")).unwrap();
    std::fs::write(sys.paths.data.join("drafts/1.txt"), "написанное").unwrap();

    let (view, cx) = open(there, cx);
    frame(cx, 16);
    cx.simulate_keystrokes("tab tab space");
    until(&view, Screen::Home, cx);
    assert!(view.read_with(cx, |view, _| view.state.saved));
    assert_eq!(sys.reg().text(&sys.root.classes(".rs"), "").as_deref(), Some("BoltText.rs"));

    view.update(cx, |view, cx| view.ask(cx));
    frame(cx, 500);
    cx.simulate_keystrokes("escape");
    frame(cx, 500);
    assert_eq!(view.read_with(cx, |view, _| view.state.screen), Screen::Home);
    view.update(cx, |view, cx| view.ask(cx));
    frame(cx, 500);
    cx.simulate_keystrokes("enter");
    until(&view, Screen::Removed, cx);
    assert!(detect(&sys).is_none());
    assert!(sys.paths.data.join("drafts/1.txt").exists(), "nobody has said that it may go");
}

/// Enter never presses the red button.
#[gpui_kit::test]
fn enter_ends_nobody(cx: &mut TestAppContext) {
    let (view, cx) = open(Launch { screen: Some("still-runs".into()), ..Launch::default() }, cx);
    frame(cx, 16);
    let first = view.read_with(cx, |view, _| view.controls.first.clone().unwrap());
    let acts = view.read_with(cx, |view, _| view.controls.acts.clone());
    let named = acts.iter().find(|(_, does)| std::rc::Rc::ptr_eq(does, &first)).map(|(name, _)| *name);
    assert_eq!(named, Some("again"));
    assert!(acts.iter().any(|(name, _)| *name == "force"));
}
