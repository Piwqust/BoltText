# What BoltText looks like

Text that is selected. A strip of a marker with a bar and a ball at both ends lies over a word. On a file the word is its ending, in the
name of the program it is "Text". In the sign the same word goes over to a second line, the selection goes with it, and its step is the
lightning.

| File | What is in it |
| --- | --- |
| `design.py` | Everything that is decided: colours, endings, the sign, the name |
| `small.py` | The sizes up to 48 dots, put by hand or drawn on the grid |
| `scene.py` | The large ones, for Blender |
| `make.py` | Puts it all together: `crates/app/icon`, `docs/media` |
| `media.py`, `social.py` | The pictures of the README and the one beside a link |
| `Onest.ttf` | The letters, under the [SIL Open Font License](OFL.txt) |

## One more kind of file

1. Add the ending to its group in `design.py`. Up to six letters stand on the large icon, up to four on the small ones.
2. If Windows or macOS should show it in their folders, render the large one. The first lines of `make.py` say how.
3. `python tools/brand/make.py icons <ending>` writes the icon, the sheets and `crates/app/icon/files.txt`, where it gets its number.
4. If BoltText should open such files on Windows, add the ending with that number to `packaging/windows/types.txt`. For macOS there is
   `packaging/macos/Info.plist`.

`cargo test` tells if the lists do not agree.

## Rules

- A colour says what a file is: green Markdown, yellow text, blue data and settings, purple code, red PDF, grey what is no text.
- The strip is the same on every page, and only the word changes. Letters never touch each other.
- The sign leans, because it is a lightning. Everything else stands upright.
- "Bolt" does not stand on green: another company has that.
