# Changelog

What changed for the people who use Letterpin. The same in Russian: [CHANGELOG.ru.md](CHANGELOG.ru.md).
The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), the numbers follow [Semantic Versioning](https://semver.org).

## [Unreleased]

### Changed

- The program is called **Letterpin**. It was Folio before, a name a dozen Markdown editors have already.

### Added

- `letterpin --version` and `letterpin --help`.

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
