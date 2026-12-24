# Changelog

What changed for the people who use BoltText. The same in Russian: [CHANGELOG.ru.md](CHANGELOG.ru.md).
The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), the numbers follow [Semantic Versioning](https://semver.org).

## [Unreleased]

## [0.4.0] - 2026-12-24

The first version for everybody: a fast, native editor for Markdown and any other text, on Windows, macOS and Linux.

### Changed

- The program is called **BoltText**. It was Folio before, a name a dozen Markdown editors have already.
- A new icon: a T that is a notepad, cut out of paper.
- A new installation begins with the themes Paper and Ink. All 23 were gone through so that every text can be read on every
  ground.

### Added

- `bolttext --version` and `bolttext --help`.
- Versions for macOS and Linux, and an installer for Windows. Settings, tabs and drafts of Folio are taken over once.
- What you typed is kept when the computer is shut down or you sign out.
- A diagram can be saved as SVG or PNG from the viewer, an image copied or saved as a copy.
- Bytes can be selected and copied in files that are not text.

### Fixed

- A file with bytes that are no letters kept a replacement sign for each of them once it was saved. Now they are written back as
  they were.
- If Windows broke off while it put the new file in the place of the old one, the only whole copy could be deleted.
- On a drive without a recycle bin BoltText asks before it deletes a file for good.
- Files that another program holds open, files with several names, and very long names can be saved.
- Export left out the text between two `---` lines.
- Finding in a folder could end the program at certain spaces, or take all memory at a line with millions of places.
- Replacing with `$1_new` deleted text.
- Copied and exported HTML carries no scripts of the document along, and diagrams load nothing by address.
- Texts and diagrams made to hang the program no longer do.
- On a Windows without the font Inter everything was in a font of the system, and nothing was bold.
- Lines put into a very large Markdown text could end the program, and the cursor could stay in a folded section.
- Formulas and blocks of HTML no longer lose their places for a moment when many lines above them are deleted.

## [0.3.0] - 2026-12-24

### Added

- Themes stand beside your text as small pages. The window tries on the one under the pointer; a click keeps it.
- The icons at the left come when the pointer goes to the edge of the window. Settings can keep them there or hide them.
- Switches for animation, for the sliding cursor, and for smooth scrolling.
- Lists, panels and the settings scroll smoothly too.

### Changed

- The side panel shows the folder of the open file. A folder opened by hand stays for its own files.
- Finding in files says in which folder it looks.
- The contents button is there only when the text has headings.
- Less empty space: a lower title, tabs and status line, tighter lists.

### Fixed

- The menu, minimize, maximize and close buttons did nothing: Windows took a click on them for moving the window.
- The cursor lagged behind while selecting. In a big file every frame counted the selected words again: 38 ms became 1.5 ms.
- The text was laid out again for every step of the panel as it opened.

## [0.2.0] - 2026-12-24

### Added

- Everything MarkText can do with a text: the menus Paragraph and Format, the block list on `/`, the format bar, tools for
  tables, pictures and links, blocks that are dragged, footnotes, folding, focus and typewriter modes.
- Formulas, and diagrams of Mermaid, PlantUML, flowchart, sequence and Vega-Lite, drawn without a browser.
- Export to HTML and PDF, printing, and through Pandoc to Word, OpenDocument, EPUB and LaTeX. Pasting from a browser or Word
  gives Markdown.
- Spelling, settings with a page of keys, reading mode, several windows.
- The program waits in memory after its window is closed, so that the next file opens at once.
- Installing as the program for text files, with a way back.

## [0.1.0] - 2026-12-24

### Added

- The first version: any text file in any common encoding, Markdown edited in its finished look, colours for 180 languages,
  tabs, the files of a folder, finding and replacing, 23 themes, files that are not text shown byte by byte.
