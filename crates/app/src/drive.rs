//! Checks by eye without anybody seeing them: a script drives the real window, parked outside the screen, with
//! real input events, and takes pictures of what came out. One step a line; `#` begins a remark.
//!
//! ```text
//! size 1280 820 · open path · do ToggleLive · theme Midnight dark · set text_size 18
//! hit x y (what Windows sees there) · click x y [count] [ctrl|shift] [right] · move x y [ms] · drag x1 y1 x2 y2 · wheel x y lines [ms until the next step]
//! real x y (Windows: a pointer as the system tells of it; it leaves the window again at once, for the real one is elsewhere)
//! press x y · pull x y [ms] · release x y (the parts of a drag, for a picture of it)
//! carry x y path (a file from another program is over the window) · drop x y · carry-away
//! window last (the steps after it go to the window opened last) · window main
//! key ctrl-f [ms until the next step] · type some text · wait 300 · shot file.bmp
//! film 8 file (that many pictures as quickly as they come: file-1.bmp and so on, for looking at what moves)
//! slow 10 (whatever moves takes ten times as long)
//! offer 9.9.9 (as if this version were ready; `offer press` comes to its button and presses it, `offer hover` only comes)
//! frames 120 (scrolls and tells how long a frame took)
//! ```
//!
//! The scripts are the same on every system: `ctrl` is ⌘ on a Mac, where the menus stand at the top of the screen and are in no
//! picture. Pictures need `--features pictures` there, and on Linux a
//! desktop that draws into memory, see `tools/smoke.py`.

use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

use gpui_kit::{
    AnyWindowHandle, App, AsyncApp, Entity, ExternalPaths, FileDropEvent, Keystroke, Modifiers, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, PlatformInput, Point, ScrollDelta, ScrollEvent, point, px,
    size,
};

use crate::{
    settings, theme, win,
    workspace::{Request, Workspace},
};

pub fn run(script: PathBuf, window: AnyWindowHandle, workspace: Entity<Workspace>, hwnd: isize, cx: &mut App) {
    let text = std::fs::read_to_string(&script).unwrap_or_else(|error| panic!("{}: {error}", script.display()));
    // The steps live as long as the program, which ends with them.
    let text: &'static str = Box::leak(text.into_boxed_str());
    cx.spawn(async move |cx: &mut AsyncApp| {
        let (first, mut window, mut hwnd) = (window, window, hwnd);
        for line in text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
            let words: Vec<&str> = line.split_whitespace().collect();
            let number = |i: usize| words.get(i).and_then(|w| w.parse::<f32>().ok()).unwrap_or(0.0);
            let at = |i: usize| point(px(number(i)), px(number(i + 1)));
            let has = |word: &str| words.contains(&word);
            let mac = cfg!(target_os = "macos");
            let modifiers = Modifiers {
                control: has("ctrl") && !mac,
                platform: has("ctrl") && mac,
                shift: has("shift"),
                alt: has("alt"),
                ..Modifiers::default()
            };
            let mut rest = 50;
            match words[0] {
                "wait" => rest = number(1) as u64,
                "offer" if matches!(words[1], "press" | "hover") => {
                    let button = cx.update(|cx| workspace.read(cx).offer_place());
                    let Some([x, y, w, h]) = button else {
                        println!("there is no button");
                        continue;
                    };
                    // On Linux the window begins inside of its shadow.
                    let around = window.update(cx, |_, window, _| crate::frame::around(window)).unwrap_or_default();
                    let button = point(around.left + px(x + w / 2.0), around.top + px(y + h / 2.0));
                    send(window, moved(button, None, modifiers), cx);
                    if words[1] == "press" {
                        send(window, down(button, MouseButton::Left, 1, modifiers), cx);
                        send(window, up(button, MouseButton::Left, 1, modifiers), cx);
                    }
                    rest = 0;
                }
                "offer" => cx.update(|cx| crate::update::pretend(words[1], cx)),
                "window" => {
                    let other = cx.update(|cx| cx.windows()).into_iter().rfind(|w| *w != first);
                    window = other.filter(|_| has("last")).unwrap_or(first);
                    hwnd = window.update(cx, |_, window, _| win::handle(window)).unwrap_or(hwnd);
                }
                "size" => drop(window.update(cx, |_, window, _| window.resize(size(px(number(1)), px(number(2)))))),
                "open" => {
                    let path = PathBuf::from(&line["open ".len()..]);
                    let _ = window.update(cx, |_, window, cx| {
                        workspace.update(cx, |workspace, cx| workspace.open(vec![Request::new(path)], window, cx));
                    });
                    let start = Instant::now();
                    cx.background_executor().timer(Duration::from_millis(1)).await;
                    while cx.update(|cx| workspace.read(cx).is_opening()) {
                        cx.background_executor().timer(Duration::from_millis(1)).await;
                    }
                    let opened = start.elapsed().as_millis();
                    let _ = window.update(cx, |_, window, cx| window.draw(cx).clear(cx));
                    let drawn = start.elapsed().as_millis();
                    while cx.update(|cx| workspace.read(cx).is_filling(cx)) {
                        cx.background_executor().timer(Duration::from_millis(1)).await;
                    }
                    println!(
                        "opened after {opened} ms, drawn after {drawn}, whole after {}",
                        start.elapsed().as_millis()
                    );
                    rest = 350;
                }
                // Somebody else writes into a file.
                "outside" => {
                    let (path, text) = line["outside ".len()..].split_once(" | ").expect("a path | a text");
                    std::fs::write(path, text).expect("a file");
                }
                "do" => {
                    let _ = window.update(cx, |_, window, cx| match cx.build_action(words[1], None) {
                        Ok(action) => window.dispatch_action(action, cx),
                        Err(error) => println!("{error}"),
                    });
                    rest = 250;
                }
                "theme" => cx.update(|cx| {
                    let name = line["theme ".len()..].trim_end_matches(" dark").to_string();
                    let dark = has("dark");
                    settings::adjust(cx, |s| {
                        s.appearance = if dark { settings::Appearance::Dark } else { settings::Appearance::Light };
                        *(if dark { &mut s.dark_theme } else { &mut s.light_theme }) = name;
                    });
                    theme::apply(cx);
                }),
                "set" => cx.update(|cx| {
                    let (key, value) = (words[1], line.splitn(3, ' ').nth(2).unwrap_or_default());
                    settings::change(cx, |s| {
                        let on = value == "on";
                        match key {
                            "text_size" => s.text_size = value.parse().expect("a number"),
                            "text_width" => s.text_width = value.parse().expect("a number"),
                            "text_font" => s.text_font = value.into(),
                            "focus" => s.focus = on,
                            "typewriter" => s.typewriter = on,
                            "wrap" => s.wrap = on,
                            "sidebar" => s.sidebar = on,
                            "language" => s.language = Some(value.into()),
                            "zoom" => s.interface_zoom = value.parse().expect("a number"),
                            "toc" => s.toc = on,
                            "toc_right" => s.toc_right = on,
                            "russian" => s.language = Some(if on { "ru" } else { "en" }.into()),
                            "section" => {
                                s.section_line =
                                    if on { settings::SectionLine::Always } else { settings::SectionLine::Never }
                            }
                            "spelling" => s.spelling = on,
                            "stay_ready" => s.stay_ready = on,
                            other => println!("what is “{other}”?"),
                        }
                    });
                }),
                "shot" => {
                    let name = &line["shot ".len()..];
                    let file = std::path::Path::new(name);
                    // macOS draws nothing that cannot be seen, so there the window is asked, and not the system.
                    #[cfg(target_os = "macos")]
                    let done = window.update(cx, |_, window, cx| win::picture_of(window, file, cx)).unwrap_or(false);
                    #[cfg(not(target_os = "macos"))]
                    let done = win::picture(hwnd, file);
                    println!("shot {name}: {done}");
                }
                "slow" => crate::motion::slow_down(number(1) as u32),
                "film" => {
                    let (start, name) = (Instant::now(), line.splitn(3, ' ').nth(2).expect("a file"));
                    for n in 1..=number(1) as usize {
                        next_frame(window, cx);
                        let file = format!("{name}-{n}.bmp");
                        #[cfg(target_os = "macos")]
                        let _ = window.update(cx, |_, window, cx| win::picture_of(window, file.as_ref(), cx));
                        #[cfg(not(target_os = "macos"))]
                        win::picture(hwnd, file.as_ref());
                        println!("{file}: {} ms", start.elapsed().as_millis());
                        cx.background_executor().timer(Duration::from_millis(1)).await;
                    }
                    rest = 0;
                }
                "move" => {
                    send(window, moved(at(1), None, modifiers), cx);
                    rest = words.get(3).map_or(rest, |_| number(3) as u64);
                }
                #[cfg(windows)]
                "real" => win::point_at(hwnd, (number(1), number(2))),
                // What Windows is told about a place: a button of the window, its title, or the inside.
                "hit" => {
                    send(window, moved(at(1), None, modifiers), cx);
                    println!("{line}: {}", win::hit(hwnd, (number(1), number(2))));
                }
                "click" => {
                    let count = number(3).max(1.0) as usize;
                    let button = if has("right") { MouseButton::Right } else { MouseButton::Left };
                    send(window, moved(at(1), None, modifiers), cx);
                    for n in 1..=count {
                        send(window, down(at(1), button, n, modifiers), cx);
                        send(window, up(at(1), button, n, modifiers), cx);
                    }
                }
                "drag" => {
                    let (from, to) = (at(1), at(3));
                    send(window, moved(from, None, modifiers), cx);
                    send(window, down(from, MouseButton::Left, 1, modifiers), cx);
                    for step in 1..=12 {
                        let part = step as f32 / 12.0;
                        let here = point(from.x + (to.x - from.x) * part, from.y + (to.y - from.y) * part);
                        send(window, moved(here, Some(MouseButton::Left), modifiers), cx);
                        cx.background_executor().timer(Duration::from_millis(16)).await;
                    }
                    send(window, up(to, MouseButton::Left, 1, modifiers), cx);
                }
                "carry" => {
                    let path = PathBuf::from(line.splitn(4, ' ').nth(3).expect("a file"));
                    let paths = ExternalPaths(vec![path].into());
                    send(window, PlatformInput::FileDrop(FileDropEvent::Entered { position: at(1), paths }), cx);
                    send(window, PlatformInput::FileDrop(FileDropEvent::Pending { position: at(1) }), cx);
                }
                "drop" => send(window, PlatformInput::FileDrop(FileDropEvent::Submit { position: at(1) }), cx),
                "carry-away" => send(window, PlatformInput::FileDrop(FileDropEvent::Exited), cx),
                "press" => {
                    send(window, moved(at(1), None, modifiers), cx);
                    send(window, down(at(1), MouseButton::Left, 1, modifiers), cx);
                }
                "pull" => {
                    send(window, moved(at(1), Some(MouseButton::Left), modifiers), cx);
                    rest = words.get(3).map_or(rest, |_| number(3) as u64);
                }
                "release" => send(window, up(at(1), MouseButton::Left, 1, modifiers), cx),
                "wheel" => {
                    send(window, wheel(at(1), ScrollDelta::Lines(point(0.0, number(3))), modifiers), cx);
                    rest = if words.len() > 4 { number(4) as u64 } else { 500 };
                }
                "key" => {
                    let key = if mac { crate::commands::same_on_mac(words[1]) } else { words[1].to_string() };
                    let stroke = Keystroke::parse_with_os(&key, crate::commands::system()).expect("a key");
                    let _ = window.update(cx, move |_, window, cx| window.dispatch_keystroke(stroke, cx));
                    rest = words.get(2).map_or(rest, |_| number(2) as u64);
                }
                "type" => {
                    for letter in line["type ".len()..].chars() {
                        let key = if letter == ' ' { "space".to_string() } else { letter.to_lowercase().to_string() };
                        let stroke =
                            Keystroke { key, key_char: Some(letter.to_string()), modifiers: Modifiers::default() };
                        let _ = window.update(cx, |_, window, cx| window.dispatch_keystroke(stroke, cx));
                    }
                }
                "frames" => frames(number(1) as usize, number(2), window, cx).await,
                "keys" => keys(number(1) as usize, words.get(2).unwrap_or(&"a"), window, cx).await,
                other => println!("what is “{other}”?"),
            }
            live_on(window, rest, cx).await;
        }
        let _ = first.update(cx, |_, _, cx| workspace.update(cx, |workspace, cx| workspace.finish(cx)));
        cx.update(|cx| cx.quit());
    })
    .detach();
}

/// Waits, and the window lives on meanwhile. A Mac draws nothing that cannot be seen: there the frames are asked for by hand,
/// or whatever moves would stand still between two pictures.
async fn live_on(window: AnyWindowHandle, milliseconds: u64, cx: &mut AsyncApp) {
    let end = Instant::now() + Duration::from_millis(milliseconds);
    if cfg!(all(target_os = "macos", feature = "pictures")) {
        while Instant::now() < end {
            next_frame(window, cx);
            cx.background_executor().timer(Duration::from_millis(8)).await;
        }
    } else {
        cx.background_executor().timer(Duration::from_millis(milliseconds)).await;
    }
}

/// What the screen does sixty times a second, for a window that has none.
fn next_frame(window: AnyWindowHandle, cx: &mut AsyncApp) {
    #[cfg(all(target_os = "macos", feature = "pictures"))]
    let _ = window.update(cx, |_, window, cx| {
        window.simulate_next_frame(cx);
        window.draw(cx).clear(cx);
    });
    let _ = (window, cx);
}

/// How long a frame takes to be laid out and painted, scrolling a little before each.
async fn frames(count: usize, step: f32, window: AnyWindowHandle, cx: &mut AsyncApp) {
    let mut took: Vec<f64> = Vec::with_capacity(count);
    let middle = window
        .update(cx, |_, window, _| window.viewport_size())
        .map_or(point(px(500.0), px(400.0)), |s| point(s.width / 2.0, s.height / 2.0));
    for _ in 0..count {
        send(window, wheel(middle, ScrollDelta::Pixels(point(px(0.0), px(-step))), Modifiers::default()), cx);
        let start = Instant::now();
        let _ = window.update(cx, |_, window, cx| window.draw(cx).clear(cx));
        took.push(start.elapsed().as_secs_f64() * 1000.0);
        cx.background_executor().timer(Duration::from_millis(1)).await;
    }
    tell("frames", took);
}

/// How long it takes from a key to the letter on the screen.
async fn keys(count: usize, key: &str, window: AnyWindowHandle, cx: &mut AsyncApp) {
    let mut took: Vec<f64> = Vec::with_capacity(count);
    let letter = (key.chars().count() == 1).then(|| key.to_string());
    for _ in 0..count {
        let stroke = Keystroke { key: key.to_string(), key_char: letter.clone(), modifiers: Modifiers::default() };
        let start = Instant::now();
        let _ = window.update(cx, |_, window, cx| window.dispatch_keystroke(stroke, cx));
        let _ = window.update(cx, |_, window, cx| window.draw(cx).clear(cx));
        took.push(start.elapsed().as_secs_f64() * 1000.0);
        cx.background_executor().timer(Duration::from_millis(10)).await;
    }
    tell("keys", took);
}

fn tell(what: &str, mut took: Vec<f64>) {
    let count = took.len();
    took.sort_by(f64::total_cmp);
    let sum: f64 = took.iter().sum();
    println!(
        "{what} {count}: middle {:.2} ms, average {:.2} ms, 99% under {:.2} ms, longest {:.2} ms",
        took[count / 2],
        sum / count as f64,
        took[count * 99 / 100],
        took[count - 1]
    );
}

fn send(window: AnyWindowHandle, event: PlatformInput, cx: &mut AsyncApp) {
    let _ = window.update(cx, |_, window, cx| window.dispatch_event(event, cx).propagate);
}

fn moved(position: Point<Pixels>, pressed_button: Option<MouseButton>, modifiers: Modifiers) -> PlatformInput {
    PlatformInput::MouseMove(MouseMoveEvent { position, pressed_button, modifiers })
}

fn down(position: Point<Pixels>, button: MouseButton, click_count: usize, modifiers: Modifiers) -> PlatformInput {
    PlatformInput::MouseDown(MouseDownEvent { button, position, modifiers, click_count, first_mouse: false })
}

fn up(position: Point<Pixels>, button: MouseButton, click_count: usize, modifiers: Modifiers) -> PlatformInput {
    PlatformInput::MouseUp(MouseUpEvent { button, position, modifiers, click_count })
}

fn wheel(position: Point<Pixels>, delta: ScrollDelta, modifiers: Modifiers) -> PlatformInput {
    PlatformInput::Scroll(ScrollEvent { position, delta, modifiers, ..ScrollEvent::default() })
}
