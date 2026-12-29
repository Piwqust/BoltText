# What BoltText looks like

A page with text. On the icon of the program one of its lines is selected, with a bar and a ball at both ends, as in the program itself.
On a file a strip of the same marker lies over the page, and on it stands the ending. In the name of the program it is "Text" that is
selected.

| File | What is in it |
| --- | --- |
| `design.py` | Everything that is decided: colours, endings, the icon, the name |
| `small.py` | The sizes up to 48 dots, put by hand or drawn on the grid |
| `shapes.py` | Outlines, letters, and pictures of them |
| `make.py` | Puts it all together: `crates/app/icon`, `docs/media` |
| `media.py`, `social.py` | The pictures of the README and the one beside a link |
| `Onest.ttf` | The letters, under the [SIL Open Font License](OFL.txt) |

## One more kind of file

1. Add the ending to its group in `design.py`. Up to six letters stand on the large icon, up to four on the small ones.
2. `python tools/brand/make.py icons <ending>` writes the icon, the sheets and `crates/app/icon/files.txt`, where it gets its number.
3. If BoltText should open such files on Windows, add the ending with that number to `packaging/windows/types.txt`. For macOS there is
   `packaging/macos/Info.plist`.

`cargo test` tells if the lists do not agree.

## Rules

- A colour says what a file is: green Markdown, yellow text, blue data and settings, purple code, red PDF, grey what is no text.
- The strip is the same on every page, and only the word changes. Letters never touch each other. Nothing sticks out of the page.
- The balls belong to what is selected: they stand on the icon of the program and in the program, and not on files.
- On a Mac the page lies on a tile, for macOS would lay it on a grey one.
- "Bolt" does not stand on green: another company has that.
