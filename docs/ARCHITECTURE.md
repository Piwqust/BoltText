# How BoltText is put together

Four crates. Only one of them knows that there is a window.

| Crate | What is in it |
| --- | --- |
| `crates/core` | Everything that works without a window: opening and saving (`file`, `encoding`), the text with its undo (`buffer`), colours of code (`syntax`), the structure of Markdown (`markdown`), HTML out and in (`html`, `from_html`), finding (`search`), folders, counting |
| `crates/diagrams` | Mermaid, flowchart, sequence, PlantUML and Vega-Lite: text in, SVG out. No network, no scripts |
| `crates/spell` | Spelling with what the system has |
| `crates/app` | The window |

Inside `crates/app/src`:

| Module | What it does |
| --- | --- |
| `editor` | The text on the screen: a GPUI element of its own with caret, selection, layout and painting. `editor/tools` holds what floats over the text: the block list, the format bar, tools for tables and pictures |
| `workspace` | The window around it: tabs, the side panel, finding, contents, themes, export |
| `desk` | All windows together: files that a second start hands over, waiting in memory |
| `commands` | Every command once, with its name and keys. Menus, the palette and the page of keys are made from this list |
| `preferences`, `settings` | The settings: `settings.rs` names them, `preferences/rows.rs` shows them. A test fails if one has no row |
| `theme`, `themes` | The colours, brought to a readable contrast when they are loaded |
| `platform` | What each system does its own way: one side for Windows, one for macOS, one for Linux |
| `frame`, `menu_bar` | The buttons of the window; the menu bar of a Mac |
| `drive` | Checks in a window nobody sees |

The window is drawn by [GPUI](https://www.gpui.rs), the engine of the Zed editor, with controls from GPUI Kit. `vendor/` holds two of
its crates for Windows with small changes, each described in its `Cargo.toml`.

## Why it is fast

- Only the lines on the screen are laid out. The place in a file is kept as "this line, and so far into it", so the size of the file
  means nothing to a frame.
- A line of a hundred megabytes, as some JSON is, is cut into rows by its number of letters, and again only the visible ones are
  laid out.
- The text is a rope ([ropey](https://crates.io/crates/ropey)): a change in the middle moves nothing else.
- Code is coloured in pieces whose state at the start is remembered. After a change the work goes on only until the state is the
  same as before.
- Files are read and written on other threads. At a cold start the file is read while the window is being made.
- A frame that takes long to prepare is never waited for: diagrams, spelling, counting and finding come in later, and the text does
  not jump when they do.
- When the last window is closed, the program hides it, gives its memory back and waits. The next start only hands over the name of
  the file and ends. The window is drawn while it is still covered, and then shown: no old text flashes.
- The driver of a graphics card takes longer to load than everything else together. On Windows the first frame is drawn by the
  processor, and the card takes over when it is ready.

## How the finished look works

The text stays what it is in the file; only the drawing differs. Every line on the screen has a map from places in the file to places on
the screen and back. Marks are left out of the drawing until the caret touches them. So a saved file differs from the old one in
exactly what was typed.

A formula, a picture or a line break stands in its line as one large letter with a width of its own. A block of several lines (a
formula between `$$`, a diagram, a piece of HTML) is drawn by its first line, and the others take no room. With the caret in it the
block turns into source again and the drawing stands below.

## What never happens

- **A file is not changed beyond what was typed.** Encoding, byte order mark and line breaks are remembered and written as they were.
- **Nothing goes online.** There is no update check, no statistics, and pictures with an address on the internet are not loaded.
- **No text is lost.** What is not saved is written to a draft while you type, and comes back at the next start.

## Checking

`cargo test` types real keys into a window that is drawn nowhere (`crates/app/src/tests.rs`). One test presses keys at random; give it
more time with `SEEDS=60 cargo test random_keys`.

Pictures and times, without a window on the screen:

```sh
bolttext --offscreen --data /tmp/empty --do steps.txt
```

The steps are listed at the top of [drive.rs](../crates/app/src/drive.rs). `frames 200 60` in such a script scrolls two hundred times and
tells how long a frame took, `keys 60 a` does the same for a letter. The table in the README is made with them, from a release build:
the middle of 200 frames, laid out and painted, without the work of the graphics card.
