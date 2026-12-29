# How to use BoltText

BoltText opens any text: Markdown notes, code, logs, config files. Double-click a file, change it and press `Ctrl+S`.

## Nothing gets lost

You can close the window at any moment. Whatever you have not saved comes back next time, together with the tabs and the place where you stopped.

BoltText stays in memory after its window is closed, so that the next file opens at once. **File → Quit** or `Ctrl+Q` ends the program. You can turn the waiting off in the settings.

When a newer version is ready, **Update** stands at the bottom. Press it whenever you like: your texts stay open. BoltText goes online for nothing else.

## Where things are

- **The menu** is behind the button with three lines at the top left, or the `F10` key.
- **The icons** for files, folder search, contents, theme and settings are at the bottom left. One click opens the side panel, the same click closes it. They can also stand on the left or be hidden: **Settings → Appearance**.
- **The number of words** stands beside the menu. Click it to see everything, and click a line there to have that number in the title.
- **At the bottom right** are the encoding, the line endings and the file type. Each can be clicked.
- `Ctrl+Shift+P` or `F1` finds any command. You need not know its name: “bigger”, “dark” or “to word” will do.
- **Themes** open next to your text. Point at one to try it on, click to keep it.

## Markdown

Marks are only visible where the cursor is. Everything else is formatted.

- `/` in an empty paragraph lists the blocks: headings, lists, tables, formulas, diagrams.
- Select some text and a formatting bar appears over it. The handles at its ends can be pulled to select more or less.
- The icon at the left of a paragraph drags the block and opens its menu.
- Point at the head of a table to align or sort a column. Cells copied in Excel or Google Sheets can be pasted into a table or an empty paragraph.
- Beside a heading you can see how many of the tasks under it are done: 3/7.
- `[[` finds a note by its name or title and links to it; `#` after that finds one of its headings. A link that leads nowhere is grey with a red line. `Ctrl+Alt+B` shows which notes link to this one.
- `Ctrl` and a click open a link, and show an image or a diagram large.
- `Ctrl+E` shows the whole source.

All marks are listed in **Help → Markdown cheat sheet**.

## Folders

`Ctrl+J` opens the side panel. It shows the folder of the file you are in. `Ctrl+Shift+O` opens another folder, and it stays there.

One click shows a file in a tab that the next file will take over, and the keys stay in the panel. `Enter` or a double click goes into the text; a double click keeps the tab, too. Files can be created, renamed (`F2`), dragged and moved to the Recycle Bin (`Delete`).

`Ctrl+Shift+F` looks through all files of that folder. Its name stands under the field. The arrows walk through what was found, `Enter` opens a place, and `Escape` leads back into the text.

## JSON

The menu of the right button has **Lay out JSON line by line**. Only the blanks between its parts change, and all of it can be taken back. A `.jsonl` file, with a record in every line, is laid out in a tab beside it and stays as it is.

## Several places at once

`Alt` and a click put one more caret into the text. `Alt+J` selects the next same word, `Ctrl+F2` all of them: what you type then goes to every place. `Shift+Alt` and the mouse select a rectangle. `Escape` leaves one caret.

## Shortcuts used most

| Keys | What they do |
| --- | --- |
| `Ctrl+O`, `Ctrl+P` | open a file, find a file by its name |
| `Ctrl+T`, `Ctrl+W`, `Ctrl+Tab` | new tab, close it, next tab |
| `Ctrl+F`, `Ctrl+R` | find, replace |
| `Ctrl+B`, `Ctrl+I`, `Ctrl+L` | bold, italic, link |
| `Ctrl+J`, `Ctrl+K` | side panel, contents |
| `Ctrl+Shift+↑`, `Ctrl+Shift+↓` | move a whole section |
| `Ctrl+=`, `Ctrl+-`, `Ctrl` + mouse wheel | size of the text |
| `Ctrl+0` | its usual size |

Every shortcut can be changed: **Settings → Shortcuts**.
