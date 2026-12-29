# How BoltText is put together

Seven crates. Only the program and its installer know that there is a window.

| Crate | What is in it |
| --- | --- |
| `crates/core` | Everything that works without a window: opening and saving (`file`, `encoding`), the text with its undo (`buffer`), colours of code (`syntax`), the structure of Markdown (`markdown`), HTML out and in (`html`, `from_html`), finding (`search`), links between files (`links`), tables from spreadsheets and their order (`columns`, `order`), JSON laid out for reading (`json`), what somebody means by the words they look for something with (`wish`), folders, counting |
| `crates/diagrams` | Mermaid, flowchart, sequence, PlantUML and Vega-Lite: text in, SVG out. No network, no scripts |
| `crates/spell` | Spelling with what the system has |
| `crates/handover` | The signs by which one BoltText gives its place to the next one |
| `crates/light` | What the program tells the three renderers about the light of an update, and the picture of a window it gets back |
| `crates/update` | How BoltText learns of a newer version on GitHub, fetches it, looks at its signature and puts it into place |
| `crates/setup` | The installer for Windows: a library that plans, does and undoes every step, and a window over it |
| `crates/app` | The window |

Inside `crates/app/src`:

| Module | What it does |
| --- | --- |
| `editor` | The text on the screen: a GPUI element of its own with caret, selection, layout and painting. `editor/tools` holds what floats over the text: the block list, the format bar, tools for tables and pictures |
| `workspace` | The window around it: tabs, the side panel, finding, contents, themes, export |
| `desk` | All windows together: files that a second start hands over, waiting in memory. `desk/hold` sees to it that a folder of drafts belongs to one program only |
| `commands` | Every command once, with its name and keys. Menus, the palette and the page of keys are made from this list. `commands/sayings` knows what else people call them |
| `preferences`, `settings` | The settings: `settings.rs` names them, `preferences/rows.rs` shows them. A test fails if one has no row |
| `theme`, `themes` | The colours, brought to a readable contrast when they are loaded |
| `platform` | What each system does its own way: one side for Windows, one for macOS, one for Linux |
| `frame`, `menu_bar` | The buttons of the window; the menu bar of a Mac |
| `page_icon` | The icons of files in the window: which ending has which, painted dot on dot |
| `motion` | How things move, in one place for the whole window: the times, the shade under the pointer, tabs and rows that go to their new places |
| `update` | The button of a newer version, and what is said about it |
| `light` | The light of an update |
| `drive` | Checks in a window nobody sees |

The window is drawn by [GPUI](https://www.gpui.rs), the engine of the Zed editor, with controls from GPUI Kit. `vendor/` holds its
window of Windows, its three renderers, the controls and the rope with small changes, each described in its `Cargo.toml`.

## Why it is fast

- Only the lines on the screen are laid out. The place in a file is kept as "this line, and so far into it", so the size of the file
  means nothing to a frame.
- A line of a hundred megabytes, as some JSON is, is cut into rows by its number of letters, and again only the visible ones are
  laid out.
- The text is a rope ([ropey](https://crates.io/crates/ropey)): a change in the middle moves nothing else.
- Code is coloured in pieces whose state at the start is remembered. After a change the work goes on only until the state is the
  same as before. Where somebody writes, the state is remembered for every line, in a block of code inside of Markdown too
  (`syntax::Piece`): mostly one line is looked through for a letter.
- What a book of Markdown consists of is found out anew when the keys rest for a moment, not for every letter. Until then what is
  known moves along with the text.
- What did not change is not laid out again: lines of code are known by their letters and colours, rows of a table by their text.
- Files are read and written on other threads. At a cold start the file is read while the window is being made.
- A file of more than 4 MB is read by eight threads (`load`): each takes a megabyte, checks its letters, takes the CRs away and builds
  a piece of the rope, and the pieces only have to be put under one root. What is not plain, such as broken bytes, goes the slow way.
- Until all of it is there, its first pages are shown (`reading`). They can be read and scrolled; writing and saving wait, for a
  beginning that is saved would be the end of the rest.
- What a Markdown text consists of is found out on the thread that reads it, so the first picture is the finished one.
- A frame that takes long to prepare is never waited for: diagrams, spelling, counting and finding come in later, and the text does
  not jump when they do.
- When the last window is closed, the program hides it, gives its memory back and waits. The next start only hands over the name of
  the file and ends. The window is drawn while it is still covered, and then shown: no old text flashes.
- The driver of a graphics card takes longer to load than everything else together. On Windows the first frame is drawn by the
  processor, and the card takes over when it is ready. What it is drawn with is made on a thread while the fonts are looked up, and
  what only a later moment needs (dropping files, some libraries of the system) comes after that frame.
- A panel that slides in moves a finished picture of the text. The text is laid out once, for the room it is going to have.
- Links are looked up on another thread, and what the disk has said is kept. Nothing is asked of another computer.

## How the finished look works

The text stays what it is in the file; only the drawing differs. Every line on the screen has a map from places in the file to places on
the screen and back. Marks are left out of the drawing until the caret touches them. So a saved file differs from the old one in
exactly what was typed.

A formula, a picture or a line break stands in its line as one large letter with a width of its own. A block of several lines (a
formula between `$$`, a diagram, a piece of HTML) is drawn by its first line, and the others take no room. With the caret in it the
block turns into source again and the drawing stands below.

## How things move

Motion answers a hand or shows where something has gone, and nothing moves by itself. Three rules hold everywhere:

- What the keys do, the choice of a tab or a row and whatever changes by itself stand there at once. Only the way things make room for
  it is shown.
- Whoever changes their mind on the way is followed at once, from where things are seen just then.
- What moves is a finished picture that is drawn somewhere else (`Settle`, `Regroup`, `Slide`). Nothing is laid out for every step, and
  a window at rest asks for no picture at all; a test holds that.

What lies over the window goes through `motion::over`: it stays for a moment after it was closed, as it was, and takes no clicks any
more; the cards over the text do the same in `editor/tools/ghost`. What can be pressed gets its shade from `motion::Touched`, and the
words and signs on it read that shade (`motion::lit`, `motion::sign`), so that nothing runs ahead of anything else. For the colours of a theme on its way `Look::between` makes a look of
its own, and pictures that take long to draw ask `Look::goal` for the one that stays.

What is selected is one path over all its rows (`editor/shape`), because its colour lets through what lies under it: two pieces that
touch would show. How long a row of it is depends on the lines beside it and on nothing else, so nothing moves while one scrolls.

## How one version takes the place of another

A program that runs can be renamed on Windows, and moved on a Mac and on Linux, so an update needs no moment without a window.
`crates/handover` holds the signs the programs give each other, `desk/leave` what they do with them:

1. The new files are ready. On Windows the installer asks the BoltText that runs to make way; on a Mac and on Linux that one knows, for
   its button was pressed.
2. That one writes everything down, lets the button in its window glow (`light`), leaves a note and a picture of the window and lets go of
   its folder and its pipe. The window stays.
3. The files change places, and the new BoltText starts with `--after <process>`. It opens its window unseen, waits for its text and
   for the graphics card, puts the picture of the old window over itself with the same glow, shows itself and says that it is there. The
   old one ends.
4. The light leaves the button and goes through the window. The letters it comes to burn, and behind it is the new window.

How the new window comes to the place of the old one differs. On Windows and on a Mac it stands right behind it until it is ready. A
program on Wayland does not know where a window is, so there the new one opens over the old one: as a window that belongs to it, which
desktops put in its middle, or, where the desktop tiles, in the moment the old one goes (`platform/linux/stand`). On a Mac the three buttons
are AppKit's own and in no frame of ours, so they are put into the picture of the old window (`platform/macos/stand`).

The light is a shader of our own over the finished frame, in four passes: where the letters are, their rays in half the size, the light,
and its glow. It stands in each of the three renderers in `vendor/` (`update_light`: Direct3D, Metal, wgpu) and hears from the program
through `crates/light`. It takes less than a millisecond of a good graphics card. Its colours are those of the marker of the theme
(`light/colours`). Without a graphics card it is made of soft shadows (`light/plain`).

The installer, `crates/setup`, sees files, registry, shell and programs only through traits, so its tests go through every way without
touching the computer, and with `--root <folder>` all of it happens in a folder that stands for one. `bolttext-pack` puts the files of
BoltText behind the end of its exe.

The two never write into one folder at once. Without a note, after an older version, the first start of a new version
lets the light come over the bare paper. `python tools/handover.py <program> --out <folder>` plays all of it with two programs that
nobody sees.

Where a new version comes from is the matter of `crates/update`. It reads one signed file of the latest release, twice a day, and fetches
the file for this computer. On Windows that is the installer, and the button starts it. On a Mac and on Linux the program starts itself
once more as a helper: that one waits until BoltText has let go of everything but its window, exchanges the old and the new one in a single step of the file system,
starts the new one, and exchanges them back if it does not answer. `python tools/update_test.py` goes the whole way on Windows, with a
server of its own.

## Where the icons come from

All of them are decided in one place, `tools/brand/design.py`: the colours, the page, and which word and colour every ending has. Up
to 48 dots they are put dot by dot or drawn on the grid, so that the letters can be read.
What comes out lies in `crates/app/icon`: sheets for the window, an `.ico` for every kind of file, and `files.txt`, which says what is
what. Windows finds the icon of a file by its number in the program, so a number is never given to another icon. A test compares it
with `packaging/windows/types.txt`, which the installer reads. How a kind of file is added: [tools/brand](../tools/brand/README.md).

## What never happens

- **A file is not changed beyond what was typed.** Encoding, byte order mark and line breaks are remembered and written as they were.
- **Nothing you write leaves the computer.** BoltText goes online for one thing: it asks GitHub for a newer version of itself, and says
  no more there than its name and its version. **Settings → Look for new versions** switches that off. There are no statistics, and
  pictures with an address on the internet are not loaded. `crates/update/src/fetch.rs` is the only place that opens a connection.
- **No text is lost.** What is not saved is written to a draft while you type, and comes back at the next start. One program holds the
  folder of drafts; another that cannot reach it has a folder of its own, and what is left there is taken in later. A draft nobody
  has written down is opened, not thrown away, and a file that cannot be read is never written over.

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
