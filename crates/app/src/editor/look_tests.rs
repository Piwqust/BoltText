//! What a Markdown text looks like, asked of the layouts of a real editor in a window drawn nowhere.

use std::{path::Path, sync::Arc};

use bolttext_core::{Selection, buffer::Lines as _};
use gpui_kit::{AppContext as _, Context, EntityInputHandler as _, TestAppContext, Window, point, px};

use super::{Editor, drawn::Sketch, hover::Press, layout::Thing};
use crate::{
    settings::{self, Settings},
    tests::{Desk, open},
};

impl Desk<'_> {
    /// Does something with the editor in its window.
    fn look<R>(&mut self, act: impl FnOnce(&mut Editor, &mut Window, &mut Context<Editor>) -> R) -> R {
        let editor = self.editor();
        let done = self
            .cx
            .update_window(self.window, |_, window, cx| editor.update(cx, |editor, cx| act(editor, window, cx)))
            .expect("the window");
        self.settle();
        done
    }

    /// The heights of all lines, with the caret in a place.
    fn heights(&mut self, caret: usize) -> Vec<f32> {
        self.look(|editor, window, cx| {
            editor.selection = Selection::caret(caret);
            editor.touch_here();
            (0..editor.rope().line_count()).map(|n| editor.layout(n, window, cx).height).collect()
        })
    }

    fn choose(&mut self, change: impl FnOnce(&mut Settings)) {
        self.cx.update(|cx| settings::change(cx, change));
        self.settle();
    }

    /// The things drawn among the letters of a line.
    fn things(&mut self, line: usize) -> Vec<&'static str> {
        self.look(|editor, window, cx| {
            let layout = editor.layout(line, window, cx);
            let objects = layout.blocks.iter().flat_map(|b| &b.rows).flat_map(|r| r.objects());
            let name = |thing: &Thing| match thing {
                Thing::Formula(..) => "formula",
                Thing::Picture(..) | Thing::Sketch(..) => "picture",
                Thing::Frame { .. } => "frame",
                Thing::Break => "break",
                Thing::Strut => "strut",
            };
            objects.map(|(.., o)| name(&o.kind)).collect()
        })
    }
}

#[gpui_kit::test]
async fn what_an_input_method_writes_is_one_step(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let mut desk = open(dir.path(), &[], cx).await;
    let think = |desk: &mut Desk, text: &str| {
        desk.look(|e, window, cx| e.replace_and_mark_text_in_range(None, text, None, window, cx));
    };
    let settle_on = |desk: &mut Desk, text: &str| {
        desk.look(|e, window, cx| e.replace_text_in_range(None, text, window, cx));
    };
    desk.new_page("да ");
    ["n", "ni", "nih", "你"].iter().for_each(|text| think(&mut desk, text));
    settle_on(&mut desk, "你好");
    assert_eq!(desk.text(), "да 你好|");
    desk.press("ctrl-z");
    assert_eq!(desk.text(), "да |", "no half of a word comes back");
    // A dead key belongs to the word it stands in.
    desk.new_page("").write("caf");
    let steps = desk.look(|e, _, _| e.steps());
    think(&mut desk, "´");
    settle_on(&mut desk, "é");
    assert_eq!((desk.text(), desk.look(|e, _, _| e.steps())), ("café|".into(), steps));
    // Given up, it leaves what it was written over.
    desk.new_page("один два").look(|e, _, cx| e.choose(0, "один".len(), cx));
    think(&mut desk, "n");
    think(&mut desk, "");
    assert_eq!(desk.look(|e, _, _| (e.rope().to_string(), e.chosen())), ("один два".into(), 0.."один".len()));
    // What it says when it has written nothing is no reason to delete what is selected.
    settle_on(&mut desk, "");
    think(&mut desk, "");
    assert_eq!(desk.text().replace('|', ""), "один два");
    // Where nothing may be written nothing is remembered either.
    desk.look(|e, _, cx| e.set_reading(true, cx));
    think(&mut desk, "ni");
    let marked = desk.look(|e, window, cx| e.marked_text_range(window, cx));
    assert_eq!((desk.text().replace('|', ""), marked), ("один два".into(), None));
}

#[gpui_kit::test]
async fn a_formula_takes_the_place_of_its_lines(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let mut desk = open(dir.path(), &[], cx).await;
    let text = "до\n$$\na\n+ b\n$$\nпосле\n\n$$\n\\foo\n$$";
    desk.new_page(text);
    let closed = desk.heights(0);
    assert!(closed[1] > 0.0 && closed[2..5] == [0.0; 3], "{closed:?}");
    assert!(closed[7..].iter().all(|h| *h > 0.0), "a formula with a mistake shows its source: {closed:?}");
    let open = desk.heights(text.find("+ b").unwrap());
    assert!(open[1..5].iter().all(|h| *h > 0.0), "{open:?}");
    assert!(open[4] > open[3] * 2.0, "what comes out of it stands under the last line: {open:?}");
    // The arrows go into the block, and to the side they come from.
    desk.press("ctrl-home down").write("!");
    assert_eq!(desk.text(), text.replacen("a\n", "!|a\n", 1));
    desk.new_page(text);
    desk.press("ctrl-home down down down down up").write("!");
    assert_eq!(desk.text(), text.replacen("+ b", "+ b!|", 1));
}

#[gpui_kit::test]
async fn marks_and_tags_stand_for_what_they_mean(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let mut desk = open(dir.path(), &[], cx).await;
    desk.new_page("а $x$ б<br>в ![г](https://a.b/c.png)\n\nконец");
    assert_eq!(desk.things(0), ["formula", "frame"]);
    let rows = |desk: &mut Desk| desk.look(|e, w, cx| e.layout(0, w, cx).blocks[0].rows.len());
    assert_eq!(rows(&mut desk), 2, "a break ends the row");
    desk.choose(|s| (s.math, s.html) = (false, false));
    assert_eq!((desk.things(0), rows(&mut desk)), (vec!["frame"], 1), "what is turned off is text");
    // The row is as tall with the caret in the formula as without it.
    desk.choose(|s| (s.math, s.html) = (true, true));
    desk.new_page("дробь $\\frac{a}{b}$\n\nконец");
    let before = desk.heights(30)[0];
    assert_eq!(desk.heights(14)[0], before);
}

/// They come back when the file is saved. Until then each of them is one sign.
#[gpui_kit::test]
async fn bytes_that_are_no_letters_can_be_seen_and_deleted(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let mut desk = open(dir.path(), &[], cx).await;
    desk.new_page("а\u{10FFFF}\u{10F123}б");
    let shown = desk.look(|editor, window, cx| {
        let layout = editor.layout(0, window, cx);
        let rows = layout.blocks.iter().flat_map(|b| &b.rows);
        let shown: String = rows.flat_map(|r| r.pieces()).map(|(_, _, line)| line.text.to_string()).collect();
        shown
    });
    assert_eq!(shown, "а\u{FFFD}\u{FFFD}б");
    desk.press("home");
    for place in [2, 6, 10, 12] {
        desk.press("right");
        assert_eq!(desk.edit(|editor, _| editor.caret()), place);
    }
    desk.press("ctrl-a ctrl-a ctrl-c");
    let copied = desk.cx.read_from_clipboard().and_then(|c| c.text()).unwrap_or_default();
    assert_eq!(copied, "а\u{FFFD}\u{FFFD}б", "other programs do not know our signs");
    desk.press("ctrl-end left backspace");
    assert_eq!(desk.text(), "а\u{10FFFF}|б");
}

#[cfg(windows)]
#[gpui_kit::test]
async fn pictures_on_other_computers_are_not_asked_for(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let mut desk = open(dir.path(), &[], cx).await;
    desk.new_page("слово");
    let file = |desk: &mut Desk, address: &str| desk.look(|editor, _, _| editor.picture_file(address));
    for far in ["//nas/a/b.png", r"\\nas\a\b.png", "%5C%5Cnas%5Ca%5Cb.png", "%2f%2fnas/a/b.png", r"\\?\UNC\nas\a\b.png"]
    {
        assert_eq!(file(&mut desk, far), None, "{far}");
    }
    assert!(file(&mut desk, "C:/a/b.png").is_some() && file(&mut desk, "file:///C:/a/b.png").is_some());
    // The text lies there too: then it is no news to that computer.
    let there = desk.look(|editor, _, _| {
        editor.file.path = Some(r"\\NAS\docs\a.md".into());
        let found = ["//nas/a/b.png", "b.png", "//other/a/b.png"].map(|a| editor.picture_file(a).is_some());
        editor.file.path = None;
        found
    });
    assert_eq!(there, [true, true, false]);
}

#[gpui_kit::test]
async fn a_page_of_html_is_drawn_whole(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let mut desk = open(dir.path(), &[], cx).await;
    let text = "начало\n\n<p align=\"center\">\n  <img src=\"a.png\" alt=\"раз\">\n  <img src=\"http://b.c/d.svg\" width=\"40\">\n</p>\n\nконец\n";
    desk.new_page(text).press("ctrl-home");
    let closed = desk.heights(0);
    assert!(closed[2] > 0.0 && closed[3..6] == [0.0; 3], "{closed:?}");
    assert_eq!(desk.things(2), ["frame", "frame"], "both stand in one row");
    let (first, second) = desk.look(|editor, _, _| {
        let second = editor.picture_of(text.find("http").unwrap()).unwrap();
        let inside = second.bounds.center();
        (editor.picture_of(text.find("a.png").unwrap()).unwrap(), editor.picture_at(inside).unwrap())
    });
    assert_eq!((first.address.as_str(), first.alt.as_str(), first.is_tag), ("a.png", "раз", true));
    assert_eq!(
        (second.width, &text[second.range.clone()]),
        (Some(40.0), "<img src=\"http://b.c/d.svg\" width=\"40\">")
    );
    assert!(first.bounds.right() <= second.bounds.left() && first.bounds.top() < second.bounds.bottom());
    let open = desk.heights(text.find("a.png").unwrap());
    assert!(open[2..6].iter().all(|h| *h > 0.0), "{open:?}");
}

#[gpui_kit::test]
async fn sections_are_folded(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let mut desk = open(dir.path(), &[], cx).await;
    let text = "# Раз\n\nтекст\n## Внутри\nещё\n# Два\nконец";
    desk.new_page(text).press("ctrl-home");
    desk.look(|editor, _, cx| editor.press(Press::Fold(0), cx));
    let folded = desk.heights(0);
    assert!(folded[0] > 0.0 && folded[1..5] == [0.0; 4] && folded[5] > 0.0, "{folded:?}");
    // The caret passes over what is hidden.
    desk.press("ctrl-home down").write("!");
    assert_eq!(desk.text(), text.replacen("# Два", "# !|Два", 1));
    desk.press("home left left left").write("?");
    assert!(desk.text().starts_with("# Раз?|\n"), "{}", desk.text());
    // Lines above move the fold along, and a place inside of it opens it.
    desk.press("ctrl-home enter");
    let now = desk.text().replace('|', "").lines().position(|l| l.starts_with("# Раз")).unwrap();
    assert!(now > 0 && desk.look(|editor, _, _| editor.is_folded(now) && editor.is_out_of_sight(now + 2)));
    desk.look(|editor, _, cx| editor.go_to(now + 2, 0, cx));
    assert!(desk.look(|editor, _, _| !editor.is_folded(now) && !editor.is_out_of_sight(now + 2)));
    desk.look(|editor, _, cx| editor.fold_all(true, cx));
    let folded = desk.heights(0);
    assert_eq!(folded.iter().filter(|h| **h > 0.0).count(), now + 2, "{folded:?}");
    // A heading that is none any more hides nothing.
    desk.look(|editor, _, cx| editor.fold_all(false, cx));
    desk.look(|editor, _, cx| editor.toggle_fold(6, cx));
    desk.press("ctrl-end home left left delete delete");
    assert!(desk.heights(0).iter().all(|h| *h > 0.0));
}

#[gpui_kit::test]
async fn the_contents_lead_to_the_headings(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let mut desk = open(dir.path(), &[], cx).await;
    desk.new_page("[TOC]\n\n# Раз\n\n## Два\n\nслова").press("ctrl-end");
    let entries = desk.look(|editor, window, cx| {
        let layout = editor.layout(0, window, cx);
        let entry = |m: &super::layout::Mark| match m {
            super::layout::Mark::Entry { rect, line } => Some((*rect, *line)),
            _ => None,
        };
        layout.marks.iter().filter_map(entry).collect::<Vec<_>>()
    });
    assert_eq!(entries.iter().map(|e| e.1).collect::<Vec<_>>(), [2, 4]);
    desk.look(|editor, _, cx| {
        let (rect, first) = (entries[1].0, &editor.frame.lines[0]);
        let origin = editor.frame.bounds.origin;
        let (x, y) = (editor.frame.left + rect.x + 2.0, first.y as f32 + rect.y + rect.h / 2.0);
        let press = editor.press_at(point(origin.x + px(x), origin.y + px(y)));
        assert_eq!(press, Some(Press::Entry(4)));
        editor.press(press.unwrap(), cx);
    });
    assert_eq!(desk.edit(|editor, _| editor.caret_line()), 4);
}

#[gpui_kit::test]
async fn what_is_drawn_above_the_window_moves_nothing_in_it(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let mut desk = open(dir.path(), &[], cx).await;
    let code = (0..12).map(|n| format!("  A{n} --> B{n}\n")).collect::<String>();
    let rest = (0..60).map(|n| format!("абзац {n}\n\n")).collect::<String>();
    desk.new_page(&format!("начало\n\n```mermaid\nflowchart\n{code}```\n\n{rest}"));
    desk.press("ctrl-home");
    // The block is drawn on another thread, and here it comes out as one large picture.
    desk.look(|editor, _, cx| {
        editor.sketches.answer(Err("нет".into()), cx.background_executor().now());
        editor.epoch += 1;
    });
    desk.look(|editor, window, cx| {
        editor.glide = 0.0;
        editor.scroll_by(300.0, window, cx);
        cx.notify();
    });
    let place = |desk: &mut Desk| {
        desk.look(|editor, _, _| {
            let line = editor.rope().line_of(editor.rope().to_string().find("абзац 3").unwrap());
            (editor.scroll.line, editor.frame.lines.iter().find(|p| p.number == line).expect("on the screen").y)
        })
    };
    let before = place(&mut desk);
    assert!((2..16).contains(&before.0), "the window begins inside of the block: {before:?}");
    let image = image::RgbaImage::from_pixel(4, 4, image::Rgba([0, 0, 0, 255]));
    let image = Arc::new(gpui_kit::RenderImage::new(vec![image::Frame::new(image)]));
    desk.look(|editor, _, cx| {
        let sketch = Sketch { image, svg: "".into(), paper: [255; 3], width: 400.0, height: 900.0 };
        editor.sketches.answer(Ok(sketch.into()), cx.background_executor().now());
        editor.epoch += 1;
        cx.notify();
    });
    let after = place(&mut desk);
    assert!((before.1 - after.1).abs() < 1.0, "{before:?} {after:?}");
    assert_eq!(after.0, 2, "the whole picture belongs to the first line");
}

#[gpui_kit::test]
async fn every_place_can_be_seen_and_clicked(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let mut desk = open(dir.path(), &[], cx).await;
    let sample = std::fs::read_to_string(Path::new("../../samples/Всё сразу.md")).unwrap().replace("\r\n", "\n");
    let odd = "a<br>\n<br><br>я ==б $x$== $\\frac{1}{2}$[^1]\n| $a$<br>`b` | ![c](d) |\n| - | - |\n| <kbd>е</kbd> | <span style=\"color:red\">ё</span> |\n\n[^1]: ^я^ &copy; <i>\n\n$$ x $$\n";
    for (text, mirrored) in [(sample.as_str(), false), (odd, false), (odd, true)] {
        desk.choose(|s| (s.right_to_left, s.sub_sup) = (mirrored, true));
        desk.new_page(text);
        desk.look(|editor, window, cx| {
            for number in 0..editor.rope().line_count() {
                let range = editor.rope().line_range(number);
                let line = editor.rope().line_text(number).into_owned();
                for src in (0..=line.len()).filter(|at| line.is_char_boundary(*at)) {
                    editor.selection = Selection::caret(range.start + src);
                    editor.touch_here();
                    let layout = editor.layout(number, window, cx);
                    if layout.height == 0.0 {
                        // The rule of a table: the caret passes it.
                        assert!(line.starts_with('|'), "{line:?} is not to be seen with the caret in it");
                        continue;
                    }
                    let spot = layout.spot(src);
                    assert!(spot.x.is_finite() && spot.y >= -20.0, "{line:?} {src}: {spot:?}");
                    let found = layout.locate(spot.x, spot.y + spot.height / 2.0);
                    let again = layout.spot(found);
                    let same = (again.x - spot.x).abs() < 1.0 && (again.y - spot.y).abs() < 1.0;
                    assert!(same, "{line:?} {src} at {spot:?}, a click there leads to {found} at {again:?}");
                    let _ = layout.strips(0..src);
                }
            }
        });
    }
}

#[gpui_kit::test]
async fn the_end_key_goes_to_the_end(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let mut desk = open(dir.path(), &[], cx).await;
    desk.new_page("раз **два**\nтри").press("ctrl-home end").write("!");
    assert_eq!(desk.text(), "раз **два**!|\nтри");
}

#[gpui_kit::test]
async fn the_end_of_a_broken_row_is_a_place_of_its_own(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let mut desk = open(dir.path(), &[], cx).await;
    // Chinese is broken between any two letters: the end of one row and the beginning of the next are one place.
    let text = "字".repeat(400);
    desk.new_page(&text).press("ctrl-home end");
    let place = |desk: &mut Desk| desk.look(|e, window, cx| (e.caret(), e.caret_spot(window, cx)));
    let (first, rows) = desk.look(|e, window, cx| {
        let layout = e.layout(0, window, cx);
        (layout.spot(0), layout.blocks[0].rows.len())
    });
    let (at, spot) = place(&mut desk);
    assert!(rows > 3 && at > 0 && at < text.len(), "{rows} rows, {at}");
    assert!(spot.y == first.y && spot.x > first.x + 100.0, "{first:?} {spot:?}");
    for keys in ["end", "down up", "home end"] {
        desk.press(keys);
        assert_eq!(place(&mut desk), (at, spot), "{keys}");
    }
    desk.press("home");
    assert_eq!(place(&mut desk), (0, first));
    // Behind the end of the row comes the second letter of the next one.
    desk.press("end right");
    assert_eq!(place(&mut desk).0, at + "字".len());
}

/// Hebrew and Arabic: the first letter of a word is its rightmost one.
#[gpui_kit::test]
#[ignore = "not laid out yet: a paragraph is one endless row, and the caret stands one letter off"]
async fn text_from_right_to_left_has_its_places(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let mut desk = open(dir.path(), &[], cx).await;
    let text = "שלום עולם";
    desk.new_page(text);
    desk.look(|e, window, cx| {
        let layout = e.layout(0, window, cx);
        let (start, end) = (layout.spot(0).x, layout.spot(text.len()).x);
        assert!(start > end + 20.0, "it begins at the right: {start} {end}");
        let strips = layout.strips(0..text.len());
        let wide: f32 = strips.iter().map(|s| s.w).sum();
        assert!(strips.iter().all(|s| s.w > 0.0) && (wide - (start - end)).abs() < 1.0, "{strips:?}");
        let found = layout.locate(start - 1.0, 10.0);
        assert_eq!(found, 0, "a click on the right half of the first letter");
    });
    desk.new_page(&"שלום עולם ".repeat(100));
    let (rows, wide, room) = desk.look(|e, window, cx| {
        let room = e.setting.as_ref().expect("it was drawn").room;
        let layout = e.layout(0, window, cx);
        (layout.blocks[0].rows.len(), layout.blocks[0].width(), room)
    });
    assert!(rows > 3 && wide <= room + 1.0, "{rows} rows, {wide} of {room}");
}

#[gpui_kit::test]
async fn the_signs_of_a_heading_have_room_in_a_narrow_window(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let mut desk = open(dir.path(), &[], cx).await;
    let text = "# Раз\n\n###### Два\n\nтри";
    desk.new_page(text).press("ctrl-home");
    for margin in [20.0, 30.0, 80.0] {
        desk.look(|e, window, cx| {
            e.setting.as_mut().expect("it was drawn").margin = margin;
            e.epoch += 1;
            for (line, at) in [(0, 0), (2, text.find("######").unwrap())] {
                e.selection = Selection::caret(at);
                e.touch_here();
                let layout = e.layout(line, window, cx);
                let (signs, title) = (&layout.blocks[0], &layout.blocks[1]);
                assert!(signs.x >= 3.0 - margin, "line {line}, margin {margin}: {}", signs.x);
                assert!(title.x == 0.0 && (signs.x + signs.width()).abs() < 1.0);
            }
        });
    }
}

#[gpui_kit::test]
async fn a_text_that_is_seen_as_a_whole_is_not_scrolled(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let mut desk = open(dir.path(), &[], cx).await;
    desk.new_page("раз\n\nдва").press("ctrl-home");
    let turned = |desk: &mut Desk| {
        desk.look(|e, window, cx| {
            let before = e.scroll;
            e.scroll_by(200.0, window, cx);
            (e.thumb().is_some(), e.scroll != before)
        })
    };
    assert_eq!(turned(&mut desk), (false, false));
    desk.new_page(&"строка\n\n".repeat(100)).press("ctrl-home");
    assert_eq!(turned(&mut desk), (true, true));
}

#[gpui_kit::test]
async fn code_ends_with_a_narrow_margin(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let mut desk = open(dir.path(), &[], cx).await;
    let text = "```rust\nа\n```\n\nконец";
    desk.new_page(text);
    let (closed, open) = (desk.heights(text.len()), desk.heights(text.find('а').unwrap()));
    assert!(closed[2] > 0.0 && closed[2] < closed[1] * 0.8, "{closed:?}");
    assert_eq!(closed[..3], open[..3], "nothing jumps when the caret comes in");
}

#[gpui_kit::test]
async fn a_page_goes_past_the_caret(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let mut desk = open(dir.path(), &[], cx).await;
    desk.choose(|s| s.smooth_scrolling = false);
    desk.new_page(&"строка\n\n".repeat(300)).press("ctrl-home down down down down");
    let place = |desk: &mut Desk| {
        desk.look(|e, window, cx| {
            let line = e.caret_line();
            let top = e.frame.lines.iter().find(|p| p.number == line).expect("on the screen").y;
            (top + e.caret_spot(window, cx).y as f64, e.top_line(), line)
        })
    };
    let before = place(&mut desk);
    desk.press("pagedown");
    let after = place(&mut desk);
    assert!((before.0 - after.0).abs() < 1.0 && after.1 > before.1 + 5, "{before:?} {after:?}");
    desk.press("pageup");
    assert_eq!(place(&mut desk).2, before.2);
    // Who only reads has no caret to be led by.
    desk.look(|e, _, cx| e.set_reading(true, cx));
    let (caret, top) = desk.look(|e, _, _| (e.caret(), e.top_line()));
    desk.press("pagedown down");
    let now = desk.look(|e, _, _| (e.caret(), e.top_line()));
    assert!(now.0 == caret && now.1 > top + 5, "{top} {now:?}");
}

/// Sections are folded and opened at random while the text is written. The caret always stands in a line that
/// is seen.
#[gpui_kit::test]
async fn folding_goes_along_with_writing(cx: &mut TestAppContext) {
    const KEYS: &[&str] = &[
        "enter",
        "backspace",
        "delete",
        "up",
        "down",
        "left",
        "right",
        "home",
        "end",
        "ctrl-home",
        "ctrl-end",
        "shift-down",
        "shift-up",
        "ctrl-x",
        "ctrl-v",
        "ctrl-z",
        "ctrl-y",
        "alt-up",
        "alt-down",
        "pagedown",
        "ctrl-a",
    ];
    let dir = tempfile::tempdir().unwrap();
    let mut desk = open(dir.path(), &[], cx).await;
    for seed in 1..=8_u64 {
        // Every other time as in a large text, which is parsed on another thread.
        super::PARSED_AT_ONCE.set(if seed % 2 == 0 { 0 } else { 300 * 1024 });
        let mut state = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15);
        let mut dice = |sides: usize| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state % sides as u64) as usize
        };
        desk.new_page("# а\n\nб\n## в\n$$\nг\n$$\n# д\n| е |\n| - |\n| ж |\n### з\nи\n## к");
        let mut done = Vec::new();
        for _ in 0..200 {
            let step = dice(5);
            match step {
                0 => drop(desk.write(["# ", "x", "\n## ", "\n"][dice(4)])),
                1 => {
                    let number = dice(12);
                    done.push(format!("fold {number}"));
                    desk.look(|editor, _, cx| {
                        let line = editor.doc().and_then(|d| d.headings.get(number).map(|h| h.line));
                        line.into_iter().for_each(|line| editor.toggle_fold(line, cx));
                    });
                }
                _ => {
                    let key = KEYS[dice(KEYS.len())];
                    done.push(key.to_string());
                    desk.press(key);
                }
            }
            let hidden = desk.look(|editor, _, _| {
                editor.selection.is_empty() && editor.is_out_of_sight(editor.rope().line_of(editor.selection.head))
            });
            assert!(!hidden, "seed {seed}: the caret is out of sight after {}", done.join(", "));
        }
    }
    super::PARSED_AT_ONCE.set(300 * 1024);
}

#[gpui_kit::test]
async fn one_knows_which_section_one_is_in(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let mut desk = open(dir.path(), &[], cx).await;
    desk.choose(|s| s.smooth_scrolling = false);
    let chapters = (0..5).map(|n| format!("# Глава {n}\n\n{}", "Абзац.\n\n".repeat(40)));
    desk.new_page(&chapters.collect::<String>()).press("ctrl-home");
    let scroll = |desk: &mut Desk, by: f64| {
        desk.look(|e, window, cx| e.scroll_by(by, window, cx));
        desk.look(|e, _, _| (e.place().here, e.place().above))
    };
    assert_eq!(scroll(&mut desk, 0.0), (Some(0), None), "the heading can be seen itself");
    // The heading goes up, the caret with it.
    assert_eq!(scroll(&mut desk, 400.0), (Some(0), Some(0)));
    let long = desk.look(|e, _, _| e.heights.above(82) - e.heights.above(0));
    assert_eq!(scroll(&mut desk, long), (Some(1), Some(1)));
    // The end of the text never comes to the top. Its last heading is read all the same.
    assert_eq!(scroll(&mut desk, 1e6).0, Some(4));
    // A heading that was chosen stands near the top with its section under it.
    desk.look(|e, _, cx| e.go_to_heading(82 * 2, cx));
    let y = desk.look(|e, _, _| e.frame.lines.iter().find(|p| p.number == 82 * 2).map(|p| p.y));
    assert!(y.is_some_and(|y| (0.0..80.0).contains(&y)), "{y:?}");
    assert_eq!(scroll(&mut desk, 0.0), (Some(2), None));
    // Nothing lies over the paragraph that is being written.
    desk.press("down down down down");
    let y = desk.look(|e, _, _| e.frame.lines.iter().find(|p| p.number == e.caret_line()).unwrap().y);
    assert_eq!(scroll(&mut desk, y - 5.0), (Some(2), None));
    desk.look(|e, _, cx| e.set_reading(true, cx));
    assert_eq!(scroll(&mut desk, 0.0), (Some(2), Some(2)), "who only reads writes nowhere");
}

#[gpui_kit::test]
async fn all_but_one_paragraph_is_dim(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let mut desk = open(dir.path(), &[], cx).await;
    desk.choose(|s| (s.focus, s.animations) = (true, false));
    desk.new_page("раз\nдва\n\nтри\n\nчетыре").press("ctrl-home");
    // Where it is bright: from which line to which.
    let bright = |desk: &mut Desk| {
        desk.look(|e, window, cx| {
            let strips = e.veils(500.0, 400.0, window, cx);
            assert!(strips.windows(2).all(|two| (two[0].0.y + two[0].0.h - two[1].0.y).abs() < 0.01), "no gaps");
            let (light, _) = strips.iter().find(|(_, dim)| *dim == 0.0).expect("a bright one");
            let middle = |p: &&super::Placed| {
                let middle = (p.y + p.layout.height as f64 / 2.0) as f32;
                (light.y..light.y + light.h).contains(&middle)
            };
            let lines: Vec<usize> = e.frame.lines.iter().filter(middle).map(|p| p.number).collect();
            lines
        })
    };
    assert_eq!(bright(&mut desk), [0, 1]);
    desk.press("ctrl-end");
    assert_eq!(bright(&mut desk), [5]);
    desk.press("enter");
    assert_eq!(bright(&mut desk), [7]);
}

/// The colour lets through what lies under it: where two pieces lay over each other it was darker, and between others there
/// was a gap.
#[gpui_kit::test]
async fn what_is_selected_is_one_figure(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let mut desk = open(dir.path(), &[], cx).await;
    let text =
        "# Раз\n\nтекст\nещё\n\n\n- пункт\n- пункт\n\n| а | б |\n| - | - |\n| 1 | 2 |\n\n[TOC]\n\n## Два\n\nконец";
    desk.new_page(text);
    let (rows, lines, entries) = desk.look(|editor, window, cx| {
        let height = f32::from(editor.frame.bounds.size.height);
        let rows = editor.figure(&(0..text.len()), height, window, cx).rows().to_vec();
        let seen = editor.frame.lines.iter().filter(|line| line.layout.height > 0.0).count();
        let contents = &editor.frame.lines.iter().find(|line| line.number == 13).expect("the contents").layout;
        (rows, seen, contents.rows(0..5, true)[0])
    });
    assert_eq!(rows.len(), lines, "every line is one row, a table row with its cells too");
    for pair in rows.windows(2) {
        assert_eq!(pair[0].y + pair[0].h, pair[1].y, "{pair:?}");
    }
    let row = rows[0].h;
    assert!(entries.h > row, "with the contents all their entries are selected: {entries:?}");
}

/// What stands under a section follows its edge, and comes to rest where it is laid out.
#[gpui_kit::test]
async fn a_section_folds_like_a_curtain(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let mut desk = open(dir.path(), &[], cx).await;
    desk.new_page("# Раз\n\nтекст\n\nещё\n\n# Два\n\nконец").press("ctrl-end");
    let at_rest = desk.look(|editor, _, cx| editor.bands_now(600.0, cx));
    assert_eq!(at_rest.1, [(0..at_rest.0.len(), None)]);
    crate::motion::slow_down(20);
    desk.look(|editor, _, cx| editor.toggle_fold(0, cx));
    let (places, bands) = desk.look(|editor, _, cx| editor.bands_now(600.0, cx));
    let [(head, None), (section, Some((top, edge))), (after, Some((from, _)))] = &bands[..] else {
        panic!("{bands:?}")
    };
    assert_eq!((head.clone(), section.len(), edge), (0..1, 5, from), "{bands:?}");
    assert!(top < edge && places[after.start] >= *edge - 1.0, "the next heading stands under the edge: {places:?}");
    assert!(
        places[section.clone()].iter().zip(&at_rest.0[1..]).all(|(now, was)| now == was),
        "the section stands still"
    );
    // Opened again on the way it turns round, and in the end nothing is left of all that.
    desk.look(|editor, _, cx| editor.toggle_fold(0, cx));
    crate::motion::slow_down(1);
    std::thread::sleep(std::time::Duration::from_millis(230));
    assert_eq!(desk.look(|editor, _, cx| editor.bands_now(600.0, cx)), at_rest);
}
