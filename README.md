<div align="center">

<p><img src="docs/media/icon.png" width="132" alt=""></p>

<picture><source media="(prefers-color-scheme: dark)" srcset="docs/media/logo-dark.svg"><img src="docs/media/logo-light.svg" width="330" alt="BoltText"></picture>

**Opens any text file at once, and shows Markdown the way it will look.**<br>
A native editor for Windows, macOS and Linux, written in Rust.

[Download](https://github.com/Piwqust/BoltText/releases/latest) · [What's new](CHANGELOG.md) · [По-русски](README.ru.md)

</div>

<picture><source media="(prefers-color-scheme: dark)" srcset="docs/media/window-dark.png"><img src="docs/media/window-light.png" width="100%" alt="The window of BoltText: a Markdown text in its finished look, and beside it the folder with an icon for every kind of file."></picture>

## You see the page, not the marks

Markdown is edited in its finished look, as in [MarkText](https://github.com/marktext/marktext), which gave the idea. The marks
appear only where the cursor is. There is no second pane to compare with.

<picture><source media="(prefers-color-scheme: dark)" srcset="docs/media/marks-dark.webp"><img src="docs/media/marks-light.webp" width="100%" alt="The cursor walks through a sentence. The stars around a bold word appear as it comes near, and go when it has passed."></picture>

Tables, tasks, footnotes, pictures and 180 languages of code are there from the start. So are formulas, and diagrams of Mermaid,
PlantUML, flowchart, sequence and Vega-Lite: they are drawn by the program itself, without a browser and without the internet.

- `/` in an empty paragraph lists every kind of block.
- Selected text gets a small bar with its formats.
- Tables, pictures and links have tools of their own, right beside them. A table can be sorted, and cells from Excel pasted into it.
- `[[` finds a note by its name, links that lead nowhere are marked, and `Ctrl+Alt+B` shows what links to the open file.
- Text pasted from a browser or from Word turns into Markdown.
- `Ctrl+E` shows the source.

## Any text file

Notes, code, logs, subtitles, settings, a letter from 1996. BoltText finds out the encoding by itself: UTF-8, UTF-16, the Windows
and DOS code pages, KOI8-R, Shift JIS, GB18030 and more. **When you save, everything you did not touch stays as it was**: the
encoding, the byte order mark, every line break. What turns out not to be text is shown byte by byte.

| File | First pages | All of it | One frame while scrolling |
| --- | --- | --- | --- |
| Log, 643 MB, 5.7 million lines | 0.07 s | 0.14 s | 1.5 ms |
| JSON, 161 MB on a single line | 0.07 s | 0.08 s | 1.4 ms |
| Markdown, 12 MB | 0.07 s | 0.2 s | 1.5 ms |
| Markdown, 1 MB, with formulas and diagrams | 0.04 s | 0.04 s | 0.9 ms |

<sub>December 2026, Windows 11 with a Core i9-14900K. How it is measured, and why it is fast: [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md).</sub>

After its window is closed the program waits in memory with next to nothing, 1.6 MB, so that the next file is on the screen in
less than a tenth of a second. You can switch that off.

## You see what a file is

Every kind of file has an icon with its ending marked on it, and the colour says what it is: green for Markdown, yellow for texts,
blue for data and settings, purple for code. They are in the window, and on Windows and macOS in your folders too, on the files that
BoltText opens.

<img src="docs/media/files.png" width="100%" alt="Icons of files: white pages with a strip of a marker over them, and on each strip an ending: md, txt, log, json, py and others.">

## Nothing gets lost

Close the window whenever you like, without saving and without a question. Next time everything is back: tabs, unsaved changes, the
place where you stopped. If another program changes a file you are working on, BoltText asks whose version to keep.

## It keeps itself up to date

When a newer version is ready, **Update** stands in the line at the bottom. Press it, and it lights up. The light goes from letter to
letter through the page, and behind it is the new version, with the same texts at the same place, saved or not.

<picture><source media="(prefers-color-scheme: dark)" srcset="docs/media/update-dark.webp"><img src="docs/media/update-light.webp" width="100%" alt="The pointer comes to the button Update, which gets the two handles of a selection. After a press it glows and throws light upwards. The light goes through the page, every letter it comes to burns and throws rays, and behind it is the new version."></picture>

That is the only thing BoltText goes online for. Twice a day it asks GitHub, and says nothing there but its own name and version. What it
fetches is signed, and one switch in the settings turns it off.

## A window without clutter

Around the text there are no buttons. A few small icons for files, finding, contents and themes stand in the line at the bottom, and
every command is one `F1` away.

There are 25 themes, and you choose them beside your own text: point at one and the window tries it on.

<picture><source media="(prefers-color-scheme: dark)" srcset="docs/media/themes-dark.png"><img src="docs/media/themes-light.png" width="100%" alt="The themes stand at the right as small pages. The text beside them wears the one under the pointer."></picture>

## Install

| System | |
| --- | --- |
| **Windows** 10 (1809) and later | [`bolttext-setup.exe`](https://github.com/Piwqust/BoltText/releases/latest/download/bolttext-setup.exe), or the [zip](https://github.com/Piwqust/BoltText/releases/latest/download/bolttext-windows-x64.zip) that needs no installing |
| **macOS** 11 and later, Apple silicon and Intel | [`bolttext-macos-universal.dmg`](https://github.com/Piwqust/BoltText/releases/latest/download/bolttext-macos-universal.dmg) |
| **Linux**, x86_64 and arm64, Wayland and X11 | AppImage, `.deb`, `.rpm` or `.tar.gz` from [the latest release](https://github.com/Piwqust/BoltText/releases/latest) |

<picture><source media="(prefers-color-scheme: dark)" srcset="docs/media/setup-dark.png"><img src="docs/media/setup-light.png" width="62%" alt="The installer for Windows: the name BoltText with a cursor before it, four choices, and one button."></picture>

The installer is for you alone and needs no administrator. If you had a BoltText up to 0.5, install this one over it once: from then on it
updates itself. The first start on each system, making BoltText the program for your text files, and going back:
[docs/INSTALL.md](docs/INSTALL.md).

From a terminal, `bolttext notes.md` opens a file in the window you have, and `bolttext app.log --line 120` goes to a line.

## Keys worth knowing

| | |
| --- | --- |
| `F1` | every command, by name |
| `Ctrl+P` | a file of the folder, by name |
| `Ctrl+F`, `Ctrl+Shift+F` | find in the text, in all files of the folder |
| `Ctrl+J`, `Ctrl+K` | files, table of contents |
| `Ctrl+E` | finished look or source |
| `Alt` + click, `Alt+J` | one more caret, the next same word |
| `Ctrl` + click | open a link, look at a picture or a diagram up close |

On a Mac it is `⌘`. Every key can be changed in the settings, and every command has its icon and its key in the menus.

## What it does not do

- Pictures from the internet: they are shown as a frame with the address. Nothing in a text makes BoltText go online.
- Word, OpenDocument, EPUB and LaTeX need [Pandoc](https://pandoc.org) for export. HTML works without it, and PDF with any browser of
  the Chrome family.
- Tables written in HTML are shown as source.

## Building it yourself

```sh
git clone https://github.com/Piwqust/BoltText
cd BoltText
cargo run --release -p bolttext
```

What each system needs for that is in [docs/BUILDING.md](docs/BUILDING.md). Reports and changes are welcome:
[CONTRIBUTING.md](CONTRIBUTING.md).

## Thanks

To [MarkText](https://github.com/marktext/marktext) for the idea and the set of functions; no code of it is in here. To
[GPUI](https://www.gpui.rs) from the Zed editor, which draws the window on the graphics card, and to everyone in
[THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).

BoltText is free under the [MIT License](LICENSE).
