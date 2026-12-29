# Changelog

What changed for the people who use BoltText. The same in Russian: [CHANGELOG.ru.md](CHANGELOG.ru.md).
The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), the numbers follow [Semantic Versioning](https://semver.org).

## [Unreleased]

## [0.6.2] - 2026-12-29

Questions, messages and everything else that comes up over the page look new. On a Mac the installing begins in BoltText itself.

### Changed

- Closing a tab with something unsaved asks in a small card right under that tab, and says how much it is about: "Save 3 changed lines before
  closing?" Enter saves, and a click beside it or Esc leaves everything as it is.
- The new name of a file is written in the same place, under its tab.
- When another program has changed your file, the three ways out stand one under another, and each says what comes of it.
- All other questions, the export and **About BoltText** are cards over a page that steps back, with the icon of the file in question.
- Messages in the corner have a sign and room for a whole sentence. The strip under a text is as calm as the rest of the window.
- The window of the disk image for the Mac is a text that is open in BoltText: "Put it into Applications", with the last word selected. BoltText
  stands on the left, the folder on the right.
- The disk has an icon of its own, and its name says which version is on it.

### Fixed

- In a question with several long answers a button stood out over the edge of its window.
- "Done: name.html" after an export was broken into single letters.
- The hint of a tab, with its whole path, no longer lies over the menu of that tab.

## [0.6.1] - 2026-12-29

A calmer selection, a new icon, and the update looks the same on all three systems.

### Changed

- On a Mac and on Linux an update looks as it does on Windows: the letters burn and throw rays, and the old window stands until the new
  one is in its place. Before, there was a moment without a window.
- The light of an update has the colours of your theme.
- Selected text is calmer: a softer colour, a straight left side, a little air around the words and rounder corners. Rows that are nearly
  of a length end at one line. Where the selection begins and ends you still see to the letter.
- BoltText has a new icon: a page with one of its lines selected. In the taskbar it looks like what it is, an editor of texts.
- The icons of files are simpler: an upright page with an even strip of colour, and the ending on it.

## [0.6.0] - 2026-12-29

BoltText updates itself now: a button in the line at the bottom, one press, and your texts stay open. An installer of its own, menus
with icons, and a window that moves softly everywhere.

### Added

- BoltText learns of new versions by itself. When one is ready, **Update** stands in the line at the bottom. One press puts it into place:
  the button lights up, the light goes from letter to letter through the page, and behind it is the new version with the same texts at the
  same place, saved or not. It works with the installer for Windows, on a Mac and with the AppImage; other packages are told of new versions.
- For that BoltText asks GitHub twice a day, and says nothing there but its name and its version. It goes online for nothing else.
  **Settings → Look for new versions** switches it off, and **Check for updates** in the list of commands asks at once.
- Every row of a menu has an icon. One that can do nothing is clearly paler, and tells why when you point at it: "Select some text
  first".
- In a file that is no Markdown the menus **Paragraph** and **Format** offer to turn on Markdown for it. The file itself stays as it is.
- **View** switches the icons of the panel and the handles on selected text on and off.
- BoltText has an installer of its own: while the files are copied its name is selected like text, and at the end it is the logo.
- BoltText may stay open while the installer brings a newer version, and nothing that is not saved gets lost.
- When you remove BoltText, settings and drafts can go into the recycle bin too.
- After an update BoltText offers to show what is new. The list opens as a tab and needs no internet.
- Files carried over the window tell what will happen: a text opens, a picture goes into the text.

### Changed

- The icons for files, search, contents, theme and settings no longer jump out at the left edge. They stand at the bottom left, where
  one click opens the panel and the same click closes it. **Settings → Appearance** can put them on the left again or hide them.
- A submenu waits for you: go to it in a straight line, across other rows, and it stays open.
- Menus come in softly, and leave out what has nothing to do with the open file.
- Selected text is one shape with round corners, over empty lines, lists and tables too. A selected row of a table is selected as a whole.
- Buttons, tabs, rows and icons answer the pointer as one: the ground, the words and the sign change together, and a sign gives way a
  little under a press.
- The bar with formats, link cards and lists leave softly too. A section folds and opens like a curtain, and pictures and diagrams come in
  softly.
- A click in the contents goes to the heading smoothly, also when it is far away.
- An update no longer takes back files you have since given to another program.
- The start page builds itself up, and in the name BoltText the second half gets selected.

### Fixed

- A second click on the menu button closed the menu and opened it again.
- A submenu that had been open deep in one menu was still open when you came back to it.
- With several lines selected dark spots appeared on empty lines, and there were gaps between the entries of a list.
- Selected diagrams and pictures were tinted twice, and of the contents inside a text only the first lines were selected.
- A button stayed lit when the pointer left the window over it.

## [0.5.0] - 2026-12-28

A new look, with an icon of its own for every kind of file. Several carets, links between notes, tables that can be sorted, and large
files that open at once.

### Added

- Every kind of file has an icon of its own with its ending marked on it: green for Markdown, yellow for texts, blue for data and
  settings, purple for code. They stand in the side panel, on the tabs and in the lists, and in the folders of Windows and macOS on
  the files that BoltText opens.
- Selected text has a handle at both ends. Pull one of them to select more or less. The settings can switch them off.
- Several carets at once: `Alt` and a click, `Ctrl+Alt+↑` and `Ctrl+Alt+↓`, `Alt+J` for the next same word, `Ctrl+F2` for all of
  them, a rectangle with `Shift+Alt` and the mouse. What was written at all of them is taken back in one step.
- `Ctrl+Shift+↑` and `Ctrl+Shift+↓` move a whole section of a Markdown text, with everything under its heading.
- While a link is written BoltText offers the files of the folder, and after `#` the headings of the file. `[[` finds a note by its
  name or title and writes an ordinary link to it. `[[Note]]` and `[[Note|words]]`, as Obsidian writes them, are links too.
- A link to a file or a heading that is not there is grey with a red line. `Ctrl` and a click on a link to a missing note offers to
  create it.
- `Ctrl+Alt+B` lists the notes that link to the open file, with the words around each link.
- Tables: a column can be sorted, numbers by size and dates by day. Cells from Excel or Google Sheets are pasted as a table or over
  the cells of one. Text with tabs, semicolons or commas can be turned into a table, and a table copied as CSV.
- A heading says how many of the tasks under it are done, 3/7. Finished tasks can be moved to the end of their list.
- While you scroll, the heading you are under stays at the top edge if the contents are hidden, and the contents follow what you read.
- JSON can be laid out line by line and put into one line again, from the menu of the right button or the list of commands. Only the
  blanks between its parts change. A `.jsonl` file is laid out in a tab beside it and stays as it is.
- Settings say what you have changed: a dot after the name, which takes the change back when you click it, and a page **Changed by
  you** with all of them.
- When BoltText ended right after its last start, it opens without the tabs and offers to open them.

### Changed

- A new look: the icon, the name, and two themes of BoltText's own, a light and a dark one. If you had Paper and Ink, the new ones
  are on after the update. Both old ones are still among the themes.
- BoltText starts about a quarter faster when it is not waiting in memory.
- The side panel, the themes and the contents slide in and out without the text being laid out again, and turn back on the way if you
  change your mind. Switches and the mark in the contents move softly. With animations switched off, in BoltText or in the system,
  everything is there at once.
- Buttons, rows and tabs answer the pointer and the press softly. The list of commands, the search field, menus and cards do not only
  come in softly, they leave so too.
- A tab you drag stays under your hand, and its neighbours make room for it. When a tab is closed, the others close the gap.
- Folders in the panel, the places found and the contents unfold smoothly, and the rows below make room. The tick of a task is drawn
  under your hand.
- One theme goes over into the next, also while you only move the pointer along the list of themes.
- The open file lies on a quiet grey ground in the panel, not in red letters.
- A click on "CRLF" or "LF" at the bottom no longer changes anything by itself: it lets you choose.
- Lists have one highlight for the keys and the mouse together. "Find file" shows the files in the same order every time: the nearest
  first, by their names.
- `Enter` never presses a red button: an answer that costs something for good has to be pressed itself.
- In a narrow or low window the search field, the list of commands and the start page fit in, and the status bar leaves out what has
  no room. Messages appear at the bottom right and cover neither tabs nor contents.
- A large file shows its first pages at once, Markdown with its looks, and the rest is read behind them. All of it is there several
  times sooner than before: several cores of the processor read it together.
- In code `Ctrl+D` selects a word, and pressed again the next same one too.
- Letters appear several times sooner in code and in `.jsonl` files. A large table or a long block of code no longer lags behind the
  keys, and writing in a very long Markdown text keeps the processor far less busy.
- Commands and settings are found by what you want: "bigger", "dark mode", with a letter wrong or on the wrong keyboard. The list of
  commands begins with those you used last and those most people come for.
- Tabs give way to each other and keep their names readable. When there are too many, an arrow beside them lists all.
- `Ctrl+Shift+F` and `Ctrl+Shift+E` always lead into the panel, and `Escape` leads back into the text. The places found in a folder
  can be walked through with the arrows and opened with `Enter`.
- The first lines of a text and the places found no longer hide under the search field. `Tab` goes from there straight to
  "Replace with", `F3` goes on finding after the field is closed, and replacing says how many places it was.
- If another program has changed a file, `Enter` no longer writes over it: saving a copy comes first, and your text replaces the other
  only when you say so.
- The name that is taken can be mended where you typed it: the question stays open and says what is wrong.
- `Ctrl+0` gives the text its usual size back.
- No bright frames around buttons, fields and the chosen theme.

### Fixed

- Among the dark themes the window went back into the light as soon as the pointer left the list.
- The hint on an empty page was cut off beside an open panel and the themes.
- The bar over a column of a table stayed when the mouse went from it straight out of the text.
- When words in the head of a table were selected, the bar with formats lay over the bar of the table.
- Two BoltText running at once, one of them as administrator for instance, could throw away each other's unsaved texts. Now each has
  its own, and what is left of the other comes back.
- When BoltText started together with Windows, its first window was too large and forgot its place and size.
- `Ctrl+Z` right after a start took back all that had not been saved the last time.
- `Ctrl+Z` after reading a file in another encoding, or after another program had changed it, left the new encoding and line endings
  for the old text.
- Unsaved texts came back also when the list of open files could not be written or read, or when another program held a draft.
- Renaming a file in the side panel could leave its tab with the old name when the letters were large and small, or while it was
  being saved.
- What was written into the page of help was not kept.
- A file on its way from a slow disk could be exported or copied before all of it was there.
- Bytes that are no letters became others when they were cut and pasted in the same file.
- Shortcuts with signs, such as `Ctrl+,` and `Ctrl+/`, work with the Russian keyboard too.
- An open menu stayed over whatever a shortcut opened. `Enter` after a new name in the side panel no longer opens the file as well.
- The search in a folder told 500 places in a file where there were more.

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
