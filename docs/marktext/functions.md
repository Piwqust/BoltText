# MarkText: inventory of user functions

Read from source: github.com/marktext/marktext, default branch `develop`, commit `b354187` (0.24.0 development version). Behaviour only, no code copied. MIT licence.

Path prefixes used below:

- `D/` = `packages/desktop/src/`
- `R/` = `packages/desktop/src/renderer/src/`
- `M/` = `packages/muya/src/` (the editor engine)
- `W/` = `packages/website/content/docs/end-user/` (user docs; the old `docs/` folder now holds only README translations)

Marks: `?` = not verified in the source. `—` = no key. "mac" = exists on macOS only, listed so that nobody looks for it on Windows.

## 1. Menus

Sources: `D/main/menu/templates/*.ts`, labels `packages/desktop/static/locales/en.json`, keys `D/main/keyboard/keybindingsWindows.ts`.

Order in the menu bar (Windows): File, Edit, Paragraph, Format, Window, Theme, View, Help. With the custom title bar the whole menu opens from the "☰ Application Menu" button at the left of the title bar; with the native title bar it is a normal menu bar. The preferences window has its own small menu: Edit (Cut, Copy, Paste, Select All) and Help.

`[x]` = checkbox item, `(o)` = radio item, `---` = separator.

### 1.1 File (`file.ts`)

| Item | Windows key | What it does |
| --- | --- | --- |
| New Tab | Ctrl+T | Empty untitled tab |
| New Window | Ctrl+N | New editor window |
| --- | | |
| Open File... | Ctrl+O | Dialog, several files at once, filter = Markdown extensions (8.1) |
| Open Folder... | Ctrl+Shift+O | Opens a folder as the project of the window (or a new window, by preference) |
| Add Folder… | — | Adds one more root folder to the side bar of this window |
| Open Recent > | | Up to 12 recent paths (files and folders) |
| &nbsp;&nbsp;--- | | |
| &nbsp;&nbsp;Search Recent... | — | Palette picker of recent files and folders |
| &nbsp;&nbsp;--- | | |
| &nbsp;&nbsp;Clear Recently Used | — | Disabled when the list is empty |
| --- | | |
| Save | Ctrl+S | |
| Save As... | Ctrl+Shift+S | |
| Auto Save [x] | — | Toggles the preference `autoSave` |
| --- | | |
| Move To | — | Dialog, moves the open file on disk; an unsaved tab is saved instead |
| Rename | — | Rename dialog for the open file; an unsaved tab is saved instead |
| --- | | |
| Import | — | Pandoc import (section 7) |
| Export > Export as HTML | — | Opens the export dialog |
| Export > Export as PDF | Ctrl+Alt+E | Opens the export dialog |
| Convert with Pandoc > | | Visible only with `showPandocConvert`: Word (.docx), OpenDocument (.odt), RTF (.rtf), EPUB (.epub), LaTeX (.tex), reStructuredText (.rst), Org mode (.org), MediaWiki (.wiki), Textile (.textile) |
| Print | — | Opens the export dialog in print mode |
| --- | | |
| Preferences | Ctrl+, | Settings window |
| --- | | |
| Close Tab | Ctrl+W | |
| Close Window | Ctrl+Shift+W | |
| --- | | |
| Quit | Ctrl+Q | |

### 1.2 Edit (`edit.ts`)

| Item | Windows key | What it does |
| --- | --- | --- |
| Undo | Ctrl+Z | |
| Redo | Ctrl+Y | |
| --- | | |
| Cut | Ctrl+X | |
| Copy | Ctrl+C | |
| Paste | Ctrl+V | |
| --- | | |
| Copy As Rich Text | Ctrl+Shift+C | Clipboard gets text/html and text/plain |
| Copy As HTML | — | HTML source as plain text |
| Paste as Plain Text | Ctrl+Shift+V | Text is read as Markdown source, HTML of the clipboard is ignored |
| --- | | |
| Select All | Ctrl+A | |
| --- | | |
| Duplicate | Ctrl+Alt+D | Copies the outermost block under the caret below itself |
| Create Paragraph | Ctrl+Shift+N | Empty paragraph after the outermost block |
| Delete Paragraph | Ctrl+Shift+D | Deletes the outermost block (list, table… as a whole) |
| --- | | |
| Find | Ctrl+F | |
| Find Next | F3 | |
| Find Previous | Shift+F3 | |
| Replace | Ctrl+R | |
| --- | | |
| Find in Folder | Ctrl+Shift+F | Search view of the side bar |
| --- | | |
| Screenshot | mac | |
| Line Ending > CRLF(Windows) (o) / LF(Linux/Mac) (o) | — | Line ending used on save of this document |

### 1.3 Paragraph (`paragraph.ts`)

All items except Promote / Demote are checkboxes that show the type of the block at the caret. Choosing the active type again turns it back into plain paragraphs (rules in 5.10).

| Item | Windows key |
| --- | --- |
| Heading 1 … Heading 6 (six items) | — (deliberately unbound on Windows) |
| --- | |
| Promote Heading | Ctrl+Plus |
| Demote Heading | Ctrl+- |
| --- | |
| Table | Ctrl+Shift+T (dialog: rows 1–30, default 4; columns 1–20, default 3) |
| Code Fences | Ctrl+Shift+K |
| Quote Block | Ctrl+Shift+Q |
| GitHub Alerts > NOTE, TIP, IMPORTANT, WARNING, CAUTION | — (only with `githubAlerts`) |
| Math Block | Ctrl+Alt+N (hidden when `texMathDollars` is off) |
| HTML Block | Ctrl+Alt+H |
| --- | |
| Ordered List | Ctrl+G |
| Bullet List | Ctrl+H |
| Task List | Ctrl+Alt+X |
| --- | |
| Loose List Item | Ctrl+Alt+L |
| --- | |
| Paragraph | Ctrl+Shift+0 |
| Horizontal Rule | Ctrl+Shift+U |
| Front Matter | Ctrl+Alt+Y |

### 1.4 Format (`format.ts`)

All are checkboxes that show the format at the caret, except Clear Formatting.

| Item | Windows key |
| --- | --- |
| Bold | Ctrl+B |
| Italic | Ctrl+I |
| Underline | Ctrl+U |
| --- | |
| Superscript | — |
| Subscript | — |
| Highlight | Ctrl+Shift+H |
| --- | |
| Inline Code | Ctrl+` |
| Inline Math | Ctrl+Shift+M |
| --- | |
| Strikethrough | Ctrl+D |
| Hyperlink | Ctrl+L |
| Image | Ctrl+Shift+I |
| --- | |
| Clear Formatting | Ctrl+Shift+R |

### 1.5 Window (`window.ts`)

| Item | Windows key |
| --- | --- |
| Minimize | Ctrl+M |
| Always on Top [x] | — |
| --- | |
| Zoom In / Zoom Out / Reset Zoom | — (also Ctrl+mouse wheel, section 8) |
| --- | |
| Full Screen | F11 |
| Bring All to Front | mac |

### 1.6 Theme (`theme.ts`)

- Follow system appearance [x]
- "Theme selection disabled when following system theme" (grey text, only while following the system; then every theme item is disabled)
- ---
- Light Themes > (o) Ayu Light, Cadmium Light, Catppuccin Latte, Everforest Light, Graphite Light, Gruvbox Light, Rosé Pine Dawn, Solarized Light, Tokyo Night Light, Ulysses Light
- Dark Themes > (o) Ayu Dark, Ayu Mirage, Cadmium Dark, Catppuccin Mocha, cyberdream, Dracula, Everforest Dark, Gruvbox Dark, Horizon Dark, Kanagawa, Material Dark, Monokai Pro, Nightfox, Nord, One Dark, Oxocarbon Dark, Palenight, Rosé Pine, Rosé Pine Moon, Solarized Dark, Synthwave '84, Tokyo Night, Tokyo Night Storm

33 themes: 10 light, 23 dark.

### 1.7 View (`view.ts`)

| Item | Windows key | Note |
| --- | --- | --- |
| Command Palette | Ctrl+Shift+P | |
| --- | | |
| Reading Mode [x] | Ctrl+Alt+R | Per tab: read-only, autosave paused |
| Source Code Mode [x] | Ctrl+E | Disables Typewriter and Focus while on |
| Typewriter Mode [x] | Ctrl+Shift+G | Caret line stays at mid-height |
| Focus Mode [x] | Ctrl+Shift+J | Fades every block but the current one |
| --- | | |
| Toggle Sidebar [x] | Ctrl+J | |
| Toggle Tabbar [x] | Ctrl+Shift+B | |
| Show Table of Contents [x] | Ctrl+K | Outline column, independent of the side bar |
| Reload Images | F5 | Drops the image cache |
| --- | | only with `--debug` |
| Show Developer Tools | Ctrl+Alt+I | only with `--debug` |
| Reload Window | Ctrl+F5 | only with `--debug` |

### 1.8 Help (`help.ts`)

Markdown Reference; Changelog; --- ; Follow Us; Support MarkText; --- ; Ask Question; Report Bug; View Source; --- ; License (all are web links); --- ; Check for Updates (only in an installed, updatable build); --- ; About (dialog). No keys.

### 1.9 Dock and jump list

- `dock.ts`: "Open...", "Clear Recent" — mac.
- Windows jump list (`D/main/app/index.ts`): Recent files and the task "New Window" (`--new-window`).

### 1.10 Keys that are in no menu

Same key table. Tabs: Ctrl+Tab next, Ctrl+Shift+Tab previous, Ctrl+PageUp switch to left, Ctrl+PageDown switch to right, Ctrl+1 … Ctrl+9 tab 1–9, Ctrl+0 tab 10. Quick Open: Ctrl+P. Indent / outdent in the engine: Ctrl+] and Ctrl+[ (`M/utils/tab.ts`, not configurable).

Every id of the table can be rebound or cleared by the user (preferences page 3.7, or `keybindings.json`).

## 2. Command palette

Sources: `R/commands/*.ts`, `R/store/commandCenter.ts`, `R/components/commandPalette/index.vue`.

Behaviour: Ctrl+Shift+P; one input, list sorted by label, filter = substring without case; Up / Down wrap around, Enter runs, Esc closes, click runs; the key of each command is shown at the right. A command can open a second list (its options) in the same box; the current value is preselected or marked "- current". In Reading Mode editing commands stay in the list but are greyed with "Unavailable in Reading Mode".

The palette repeats most menu items (not: Cut / Copy / Paste, Copy As…, Paste as Plain Text, Select All, Find Next / Previous, GitHub Alerts, Convert with Pandoc, Table of Contents, Reload Images, Zoom In / Out / Reset, Follow system appearance, most of Help). Commands that are in **no** menu, or offer more than the menu:

| Command | Id | What it does |
| --- | --- | --- |
| Quick Open (Ctrl+P) | `file.quick-open` | Empty query: recently opened files, then open tabs. Query (300 ms debounce): matches in recent and open files by name first, then by path (a query with `/` or `\` matches the whole path, `*` is a wildcard), then Markdown files from all side bar roots; stops with a notice after 30 found files. Groups "recently opened" / "file results". × removes an entry from the recent list |
| Quick Open Recent | `file.quick-open-recent` | Same as Search Recent…: groups folders / files, name + folder shown, × removes the entry |
| Change Encoding | `file.change-encoding` | 36 encodings (list in 8.4); the current one first; takes effect at the next save; BOM encodings are shown but cannot be chosen |
| Change Line Ending | `file.line-ending` | CRLF / LF for this document |
| Trailing Newline | `file.trailing-newline` | Trim all trailing newlines / Ensure single newline / Disabled, for this document |
| Toggle Auto Save | `file.toggle-auto-save` | |
| Show in Side Bar | `file.reveal-in-sidebar` | Expands the tree to the active file |
| Zoom | `file.zoom` | 62.5 %, 75 … 200 % in steps of 12.5 |
| Change Theme | `window.change-theme` | Only 6 themes: Cadmium Light, Dark, Graphite, Material Dark, One Dark, Ulysses |
| Reset Paragraph | `paragraph.reset-paragraph` | Unwraps the whole list or quote; any other block becomes a paragraph |
| Outline: Collapse All / Expand All | `view.outline-collapse-all`, `view.outline-expand-all` | Folds the outline tree |
| Text Direction | `view.text-direction` | Left to Right / Right to Left (sets the preference) |
| Cycle Forward / Cycle Backward | `tabs.cycleForward`, `tabs.cycleBackward` | Next / previous tab |
| Switch Language (spelling) | `spellchecker.switch-language` | Dictionary for this session only; warning when spelling is off |
| User Guide, Markdown Syntax | `docs.user-guide`, `docs.markdown-syntax` | Web pages |
| Check for Updates | `file.check-update` | Updatable builds only |

## 3. Preferences

Sources: `D/shared/preferences/schema.json` (types), `packages/desktop/static/preference.json` (initial values, they win over the schema), `D/shared/types/preferences.ts`, `R/prefComponents/**`, `D/main/dataCenter/index.ts`.

The window: categories at the left in the order below, a search field over all settings and shortcuts (jumps to the setting), changes apply at once, no OK button. File: `preferences.json` in the data folder; a wrong single value falls back to its default, an unreadable file is left untouched and read-only.

"Default" is the value of a fresh installation. bool = switch.

### 3.1 General

| Key | Label | Type / values | Default |
| --- | --- | --- | --- |
| language | Interface language | en, zh-CN, zh-TW, es, fr, de, ja, ko, nl, pt, tr, ru, it, pl | system language, else en |
| defaultOpenMode | Default mode for opened files | edit = Edit Mode, read = Reading Mode | edit |
| openFilesInNewWindow | Open files in new window | bool | false |
| openFolderInNewWindow | Open folders in new window | bool | false (replaces the folder in the window) |
| tocPosition | Default table of contents position | left, right | left |
| wordWrapInToc | Wrap text in table of contents | bool | false |
| openedFilesInSidebar | Show opened files | bool | true |
| autoRevealInSidebar | Reveal the active file in the sidebar | bool | true |
| openFilesInPreviewMode | Open sidebar files in preview tabs. Editing or double-clicking keeps the tab open. | bool | true |
| treePathExcludePatterns | File tree exclusion rules | list of glob patterns, Enter adds, × removes | [] |
| fileSortBy | File Sort By | created, modified, title (File Name) | created |
| fileSortOrder | Sort Order | asc, desc (labels: A → Z / Z → A, or Oldest / Newest First) | asc |

### 3.2 Appearance

| Key | Label | Type / values | Default |
| --- | --- | --- | --- |
| followSystemTheme | Follow system appearance | bool | true |
| theme | Theme (when not following) | 33 ids, picker with previews, search and filter All / Light / Dark | light or dark, from the system |
| lightModeTheme | Light mode theme | light themes | light |
| darkModeTheme | Dark mode theme | dark themes | dark |
| customCss | Custom CSS | text, applied after the theme | "" |
| titleBarStyle | Title Bar Style (restart needed) | custom, native | custom |
| hideScrollbar | Hide scrollbars | bool | false |
| smoothScrolling | Smooth Scrolling (restart needed) | bool | true |
| zoom | Zoom | 0.5 … 2.0 in steps of 0.125 | 1.0 |
| fontSize | Font size | 12–32 px | 16 |
| codeFontSize | Code block font size | 12–28 px | 14 |
| lineHeight | Line height | 1.2–2.0, step 0.1 | 1.6 |
| editorFontFamily | Font family (several allowed) | installed fonts | Open Sans |
| codeFontFamily | Code font family (inline code and blocks; monospace fonts only) | installed fonts | DejaVu Sans Mono |
| editorLineWidth | Maximum editor content width | "" or number + ch / px / % | "" |

### 3.3 Editing

| Key | Label | Type / values | Default |
| --- | --- | --- | --- |
| autoPairBracket | Auto close brackets | bool | true |
| autoPairMarkdownSyntax | Auto-pair Markdown markers | bool | true |
| autoPairQuote | Auto close quotes | bool | true |
| tabSize | Tab key input | 1, 2, 3, 4 spaces or "tab" (real tab character) | 4 |
| textDirection | Text Direction | ltr, rtl | ltr |
| autoCheck | Link parent and child tasks | bool | false |
| codeBlockLineNumbers | Show line numbers (code blocks) | bool | false |
| trimUnnecessaryCodeBlockEmptyLines | Remove empty lines (first and last of a code block, on load) | bool | true |
| wrapCodeBlocks | Wrap code blocks | bool | false |
| spellcheckerEnabled | Enable spell checking | bool | false |
| spellcheckerNoUnderline | Hide marks for spelling errors (suggestions stay) | bool | false |
| spellcheckerLanguage | Default language | list of the available dictionaries | en-US |
| (custom dictionary) | Custom Dictionary | table of added words, each with Delete | empty |
| hideQuickInsertHint | Hide quick insert hint | bool | false |
| hideLinkPopup | Hide link popup | bool | false |
| sourceCodeLineNumbers | Show line numbers in source code mode | bool | true |

### 3.4 Files & saving

| Key | Label | Type / values | Default |
| --- | --- | --- | --- |
| autoSave | Auto save | bool | false |
| autoSaveDelay | Auto save delay | 1000–10000 ms, step 100 (the file accepts more) | 5000 |
| startUpAction | On startup | restoreAll = Restore all windows, restoreLastWindow = Restore the last active window, openLastFolder = Open the last workspace, folder = Open the selected folder, blank = New blank document | restoreAll |
| defaultDirectoryToOpen | Select Folder (only with "folder") | path | "" |
| restoreLayoutState | Restore window layout (size, position, panes, tree folds) | bool | true |
| restoreEditors | Restore opened files | bool | true |
| restoreViewState | Restore reading positions and selections | bool | true |
| endOfLine | Default file line ending (new files, mixed or undetected endings) | default (system), crlf, lf | default |
| defaultEncoding | Default encoding (new files) | 36 encodings (8.4) | utf8 |
| autoGuessEncoding | Auto detect encoding | bool | true |
| autoNormalizeLineEndings | Auto-normalize line endings to LF on open | bool | false |
| trimTrailingNewline | Trailing Newlines | 0 Trim All, 1 Ensure One, 2 Preserve, 3 Do Nothing | 2 |

### 3.5 Markdown

| Key | Label | Type / values | Default |
| --- | --- | --- | --- |
| preferLooseListItem | Prefer loose list items | bool | true |
| bulletListMarker | Bullet list marker | * - + | - |
| orderListDelimiter | Ordered list delimiter | . ) | . |
| listIndentation | List Indentation | dfm, tab, 1, 2, 3, 4 spaces | 1 |
| frontmatterType | Frontmatter Type (for new blocks) | - YAML, + TOML, ; JSON with Semicolon, { JSON with Braces | - |
| superSubScript | Super/Sub script | bool | false |
| footnote | Footnote | bool | false |
| texMathDollars | TeX math with $ and $$ | bool | true |
| texMathGfm | GitHub TeX math (dollar + backtick inline, and a `math` code fence) | bool | false |
| texMathSingleBackslash | TeX math with single-backslash delimiters | bool | false |
| texMathDoubleBackslash | TeX math with double-backslash delimiters | bool | false |
| fancyLists | Letter and Roman numeral lists | bool | false |
| highlightSyntax | Highlight (==text==) | bool | false |
| inlineDiff | Inline diff ({+ … +}) | bool | false |
| githubAlerts | Enable GitHub Alerts | bool | false |
| multilineBlockquote | Multiline blockquote (>>>) | bool | false |
| isHtmlEnabled | Enable HTML support | bool | true |
| cjkEmphasis | CJK emphasis compatibility | bool | true |
| softNewlineAsSpace | Treat soft newlines as spaces | bool | false |
| mermaidLightTheme | Mermaid theme for light MarkText themes | default, forest, neutral, base, dark, neo, neo-dark, redux, redux-dark, redux-color, redux-dark-color | default |
| mermaidDarkTheme | Mermaid theme for dark MarkText themes | same list | dark |
| sequenceTheme | Sequence Theme | hand, simple | hand |
| plantumlServer | PlantUML Server URL | http(s) URL | https://www.plantuml.com/plantuml |
| preferHeadingStyle | Prefer Heading Style | atx, setext — control is disabled, always atx | atx |

### 3.6 Images & export

Stored partly in `preferences.json`, partly in the "data center" file `dataCenter.json` (marked DC).

| Key | Label | Type / values | Default |
| --- | --- | --- | --- |
| imageInsertAction | The default behavior after pasting or dragging the image to MarkText | upload = Upload to cloud, folder = Copy to folder, path = Use absolute path | path |
| imageFolderPath (DC) | Global image folder | path; buttons Choose folder…, Show in Folder | `<data folder>/images` |
| imagePreferRelativeDirectory | Prefer relative directory | bool | false |
| imageRelativeDirectoryBase | Copy image relative to | file, folder (project root) | file |
| imageRelativeDirectoryName | Relative folder name; `${filename}` = document name | relative path | assets |
| currentUploader (DC) | Image Uploader (shown with "upload") | picgo = PicGo-Core (runs `picgo u <path>`), cliScript = CLI Script | picgo |
| — | PicGo detection with Check again, install and usage guide, debug info | | |
| cliScript (DC) | Script Location | path of an executable script; started with the image path as its only argument, its standard output is the image URL | "" |
| showPandocConvert | Enable Pandoc conversion (shows the detected path; disabled when Pandoc is not found) | bool | false |

### 3.7 Keyboard shortcuts

Sources: `R/prefComponents/keybindings/*`. List of all commands in the groups File, Edit, Format, Paragraph, View, Window and navigation. Each row: switch on / off (off = unbound, on = default key back or record a new one), name, key; a click on the key records a new combination (Esc cancels). A key that is already used is refused with a notice and a link to the other command. Buttons: Restore defaults; Dump Keyboard Info (debug mode only). Changes work at once in all windows. File: `keybindings.json`, `{ "command.id": "Ctrl+Shift+X" }`, `""` = no key; skipped with `--safe`.

### 3.8 Only in `preferences.json` (no control)

| Key | Meaning | Default |
| --- | --- | --- |
| sourceCodeModeEnabled | Start in source code mode | false |
| searchExclusions | Globs left out of Find in Folder | [] |
| searchMaxFileSize | "" or 50K / 10M / 2G | "" |
| searchIncludeHidden | Search hidden files | false |
| searchNoIgnore | Do not respect .gitignore etc. | false |
| searchFollowSymlinks | Follow symbolic links | true |
| watcherUsePolling | Poll for file changes (network drives) | false |
| screenshotFolderPath, webImages, cloudImages (DC) | Internal lists | |

## 4. Floating tools of the editor

Sources: `M/ui/*`, registered in `R/components/editorWithTabs/editor.vue`. The desktop app switches off the engine's own shortcut handling and shows the user's current keys in the tooltips. All tools hide on a scroll of more than 50 px, on Esc and on a click elsewhere, flip to the other side when there is no room, and do not appear in Reading Mode (`M/ui/baseFloat/index.ts`); only the front button stays, without actions. List pickers share the keys Up / Down (wrap), Tab = next, Enter = take (`M/ui/baseScrollFloat/index.ts`).

### 4.1 Quick insert (`paragraphQuickInsertMenu`)

Appears when a paragraph holds only `/` (or `、`) plus non-space characters. An empty paragraph shows the hint "Type / to insert..." (`hideQuickInsertHint`); after `/` alone the hint is "Search keyword...". The text after `/` is a fuzzy search over title (translated and English) and subtitle, best group first; "No result" otherwise. Choosing replaces the paragraph.

1. BASIC BLOCKS: Paragraph; Horizontal Line (adds a paragraph below); Front Matter (only in the first top-level paragraph; inserted at the document start)
2. HEADINGS: Heading 1 … Heading 6
3. ADVANCED BLOCKS: Table Block (opens the table picker); Display Math (needs `texMathDollars`); HTML Block (`<div>` pair, caret inside); Code Block; Quote Block
4. GITHUB ALERTS (only with `githubAlerts`, top level only): NOTE, TIP, IMPORTANT, WARNING, CAUTION
5. LIST BLOCKS: Order List; Bullet List; To-do List
6. DIAGRAMS: Vega Chart; Mermaid; Plantuml; Flowchart; Sequence

### 4.2 Front button (`paragraphFrontButton`)

A handle left of the outermost block under the mouse (found up to 100 px to the left of the text). Shows the icon of the block type; on hover a grip. Click opens the front menu. Press for 300 ms, then drag = move the block: a ghost of the block follows, a line shows the place (above or below a block); front matter cannot be moved and nothing can go above it. In Reading Mode only the type icon is shown, without click and drag.

### 4.3 Front menu (`paragraphFrontMenu`)

Opens from the front button; hides when the mouse leaves. In order:

1. Row of icons "turn into" (active type marked):
   - empty paragraph: everything of 4.1 except front matter
   - paragraph with text: Paragraph, Heading 1–6, Quote, Order / Bullet / To-do list, alerts
   - heading: Paragraph, Heading 1–6
   - list: Order / Bullet / To-do; the active type again = unwrap to paragraphs
   - quote or alert (with `githubAlerts`): the alert types, Quote, Paragraph
   - other blocks: no row
2. ---
3. Duplicate (Ctrl+Alt+D) — not for front matter
4. Copy as ▸ Markdown / HTML / Rich Text (whole block) — not for front matter
5. New Paragraph (Ctrl+Shift+N), below
6. Delete (Ctrl+Shift+D)

### 4.4 Format picker (`inlineFormatToolbar`)

Appears above a non-empty text selection inside one block after the mouse button is released (or by keyboard selection). Not for a selection made by Find, not while composing, not in code. Active formats are highlighted; a click toggles and keeps the bar open, except Link and Image.

Order: Bold ("Emphasize"), Italic, Underline (`<u>`), Strikethrough, Highlight (`<mark>`), Text color, Inline Code, Inline Math, Link, Image, "Eliminate" (clear formats).

Text color: click = reset both colours; the small arrow opens a panel on hover: Text color — Default, Gray, Red, Orange, Yellow, Green, Blue, Purple; Background color — No background + 15 tints in the same hues; button Reset. Written as an HTML span with a style; the same colour again removes it.

Highlight is offered in the bar and menu always; it writes `<mark>`, the `==` form is only read (`highlightSyntax`).

### 4.5 Table picker (`tableChessboard`)

For Table Block from quick insert or the front menu. Grid 6 rows × 8 columns, mouse over = size, click = insert; below it two number fields "rows x columns" (Up / Down change by one, Enter confirms, larger sizes possible) and OK. The menu item and shortcut Table open a dialog instead (1.3).

### 4.6 Table column tools (`tableColumnToolbar`)

Appears above the first row of a table when the mouse is just above it (27 px), for the column under the mouse. Align Left, Align Center, Align Right (the active one marked; the same again resets to no alignment), Insert Column left, Insert Column right, Remove Column.

### 4.7 Table drag bar and its menu (`tableDragBar`, `tableRowColumMenu`)

A bar at the right edge of a row or at the bottom of a column when the mouse is within 20 px outside the table.

- Press 300 ms and drag: moves the row or the column, neighbours slide with an animation (300 ms); also the header row can change place.
- Click: menu. Row: Insert Row Above, Insert Row Below, Remove Row. Column: Insert Column Left, Insert Column Right, Remove Column.
- Removing the last row or column removes the table.

### 4.8 Image selector (`imageEditTool`)

Appears for a new image (menu Image, format picker), on a click on an empty ("Click to add an image") or broken ("Load image failed") image placeholder, and from "Edit Image". Two tabs:

- Select: button Choose Image (system dialog; jpeg, jpg, png, gif, svg, webp)
- Embed link (default): field "Image link or local path"; button Embed Image; link "full mode" adds the fields Alt text and Image title ("simple mode" back). Enter confirms.

While a path is typed a list of matching folders and images appears (`imagePicker`): Up / Down / Tab move, Enter takes. A local path then goes through the image action of the preferences (keep path, copy to folder, upload).

### 4.9 Image toolbar (`imageToolbar`)

Above a selected image (one click selects). Keys while an image is selected (`M/selection/ImageSelection.ts`): Space = open in the viewer, Left / Right = caret before / after it, Backspace / Delete / Enter = delete it; Ctrl+click = open in the viewer (or the link around the image).

Items: Edit Image; Inline Image; Align Left; Align Center; Align Right (active one marked); Remove Image. An aligned or resized image is written as an `<img>` tag with `data-align` / `width`.

### 4.10 Image resize bar (`imageResizeBar`)

Two vertical handles at the left and right edge of a selected image; dragging changes the width live, minimum 50 px, height follows.

### 4.11 Link tools (`linkTools`)

On mouse over a rendered link (Markdown, reference, HTML `<a>`), not while its source is being edited and not for bare auto links; off with `hideLinkPopup`. Two buttons: Unlink (keeps the text), Open. Hides 0.5 s after the mouse leaves. Without a usable address only Unlink. Ctrl+click opens any link directly.

### 4.12 Emoji picker (`emojiSelector`)

While typing `:name` inside an emoji token. Fuzzy search in aliases and tags, grouped: Smileys & Emotion, People & Body, Animals & Nature, Food & Drink, Travel & Places, Activities, Objects, Symbols, Flags. Enter or click writes `:alias:`.

### 4.13 Code picker (`codeBlockLanguageSelector`)

While typing the language after an opening fence (three backticks or tildes) and in the language field of a code block. List of languages with file icons. Taking one after a fence creates the block at once: `mermaid`, `flowchart`, `sequence`, `plantuml`, `vega-lite` become diagram blocks, `math` a maths block (with `texMathGfm`), all else a code block.

### 4.14 Footnote tool (`footnoteTool`)

Click on a footnote reference `[^id]`. Shows the first 100 characters of the definition and the button "Go to" (scrolls and puts the caret there); without a definition "Can't find footnote…" and the button "Create" (adds an empty definition at the document end).

### 4.15 Preview tools (`previewToolBar`)

Top right corner of a rendered HTML, maths or diagram block under the mouse. View diagram (diagrams only: opens the media viewer), Edit block, Delete block.

### 4.16 Tooltip

Text 15 px below any element of the document that carries a `data-tooltip` attribute, while the mouse is over it (`M/ui/tooltip`). Which elements carry one: ? (see the end).

### 4.17 Media viewer (`R/components/mediaViewer/index.vue`, `W/IMAGES.md`)

Full window view of an image (Ctrl+click, or Space on a selected image, or a plain click in Reading Mode) or a diagram ("View diagram"). Opens fitted to the window. Buttons: Close; Zoom out; the percentage (= Actual size); Zoom in; Fit to window; diagrams only: Save as SVG, Save as PNG (save dialog, `<type>-diagram.svg / .png`); Copy image (as PNG). Wheel zooms, dragging pans. Keys: + / - zoom (×1.25), 0 fit, 1 actual size, arrows pan 40 px (with Shift 160 px), Tab / Shift+Tab move between the buttons, Esc closes.

### 4.18 Controls inside blocks

- Heading (`M/block/commonMark/headingCopyLink`, `headingFoldToggle`, `atxHeading/foldSection.ts`), on mouse over: "Copy anchor link to this heading" (puts `#slug` in the clipboard, shows a tick) and "Fold / Unfold this section". Folding hides everything up to the next heading of the same or a higher level; ATX headings only; Ctrl+Shift+[ toggles the heading at the caret; view only, never written to the file, remembered with the session.
- Code block: button "Copy content"; language field above the code ("Input Language Identifier..."); optional line numbers.
- Task item: the checkbox is clickable (5.4).

## 5. Typing behaviour

Sources: `M/block/base/{content,format}.ts`, `M/block/content/*`, `M/editor/*`, `M/clipboard/*`, `M/selection/*`, `M/muya.ts`, `M/utils/tab.ts`.

### 5.1 View of the text

One WYSIWYG view: a block shows its rendered form, the Markdown markers of the inline element at the caret become visible, all others are hidden. HTML, maths and diagram blocks show the rendered result and open their source on a click or with "Edit block". Source Code Mode shows the whole file as Markdown text (5.12).

### 5.2 Auto pairing

| Pair | Preference | When |
| --- | --- | --- |
| `(` `[` `{` | autoPairBracket | caret at line end or before white space |
| `"` `'` | autoPairQuote | same; `'` not after a letter or digit |
| `*` `$` `` ` `` `~` `_` | autoPairMarkdownSyntax | inline text only, previous character not alphanumeric, not after `\`, not inside inline code or maths |

- Typing the closing character in front of the same character steps over it.
- Backspace between an empty pair deletes both; Delete too.
- With a selection an opening character wraps the selection, which stays selected (brackets, quotes, `* $ ~ _` and backtick).
- `*` + space typed inside a fresh `**` drops the second star, so a bullet list starts.
- In code blocks only brackets and quotes pair.

### 5.3 Conversion while typing (not in table cells)

| Typed | Result |
| --- | --- |
| `-`, `*`, `+` + space | bullet list, marker kept |
| `1.` or `1)` + space | ordered list, number and delimiter kept |
| `[ ]` or `[x]` + space at the start of a list item | task item (in ordered lists as well) |
| `#` … `######` + space | heading 1–6 |
| text, line break, `===` or `---` (3 or more) | setext heading 1 / 2 |
| `>` + text | quote |
| 4 spaces at the start of a paragraph | indented code block |
| `***`, `---`, `___` | horizontal rule |
| `a.`, `IV)`, `(1)`, `#.` + space | lettered / Roman / decimal / automatic list (only `fancyLists`; a capital letter with a full stop needs two spaces) |
| `/` or `、` | quick insert (4.1) |
| `:name` | emoji picker (4.12) |

Deleting the marker turns the block back into a paragraph. On Enter:

| Line | Result |
| --- | --- |
| `$$` | maths block |
| three backticks or tildes, with or without a language | code block, or diagram for a diagram language |
| a line like `\|a\|b\|` | table with these header cells, caret in the second row |
| a line that is only an opening block tag, `<div>` | HTML block |
| `>>>` | fenced quote (only `multilineBlockquote`) |
| `[!NOTE]` (TIP, IMPORTANT, WARNING, CAUTION) as the first line of a quote | alert (only `githubAlerts`) |

### 5.4 Enter

- Paragraph: split at the caret. Heading: the text behind the caret becomes a paragraph; caret at the start = empty paragraph above; empty heading = paragraph; folded heading = new heading of the same level after the folded section.
- Shift+Enter: soft line break in the same paragraph; a second one on an empty line acts as Enter. In a heading it inserts `<br/>`.
- List: new item, a task item starts unchecked. Empty item: leaves the list (in the middle: splits it). An item can hold several paragraphs; Enter in an empty paragraph of an item starts a new item.
- Quote, alert: Enter in an empty line leaves the quote (in the middle: splits it).
- Code block: keeps the indentation; between `{}`, `[]`, `()`, `><` adds an indented line; Shift+Enter leaves the block below. In the language field: jumps into the code.
- Table: caret to the first cell of the next row, after the last row to the block below (created if missing); Shift+Enter = `<br/>` in the cell; Ctrl+Enter = new row below.
- Selection over several blocks: deletes it, then splits.

Task checkbox: click toggles. With `autoCheck` a parent sets all its children, and children set the parent (checked only when all are). (The engine can also move checked items to the list end; the desktop app never turns that on.)

### 5.5 Tab

- At the start of a list item: Tab makes it a child of the item above, Shift+Tab moves it one level out.
- Inside a format before its closing marker (`**`, `` ` ``, link text, link address, HTML tag…): Tab jumps behind the marker.
- Else Tab inserts `tabSize` spaces or a tab character; Shift+Tab removes leading indentation.
- Selection over several paragraphs or items: indents / outdents all of them.
- Ctrl+] and Ctrl+[: indent and outdent paragraphs, list items and code lines from any caret position.
- Table: Tab next cell, Shift+Tab previous cell.
- Code block: with a selection indents the lines, Shift+Tab outdents. In HTML-like languages `tag#id.class` + Tab expands to the element (img, input, a, link get their usual attributes).

### 5.6 Backspace, Delete, arrows

- Backspace at the start: heading → paragraph; first paragraph of a quote leaves the quote; alert → quote; list item → paragraph in the item above or out of the list; footnote definition unwrapped; paragraph joins the block above; code block → paragraph with its text; empty table removed, else previous cell. Right behind an image: first press selects the image, second deletes it. Right behind a hidden format marker: removes the marker pair, keeps the text.
- Delete at the end joins the following paragraph; never joins code or tables.
- Up / Down cross blocks and keep the column; in tables they move between rows; Down in the last block adds an empty paragraph when needed. Left / Right cross block ends; mirrored for right-to-left. Extending a selection into a folded section unfolds it.
- Ctrl+Backspace, Ctrl+Delete, Ctrl+arrows, Home, End, Page keys: system standard.

### 5.7 Select all and selection in tables

- Ctrl+A in steps: text of the block, then the whole document. In a table: cell, then table, then document.
- Dragging from cell to cell selects a rectangle of cells. Ctrl+C copies it as a Markdown table (a single cell as plain text). Delete / Backspace empties the cells, a second press removes rows or columns that are fully selected, or the table. Ctrl+X with the whole table selected removes it.

### 5.8 Format commands

- Toggle on selection or at the caret (then between markers); white space at the ends of the selection is left out; works over several blocks at once, block by block.
- Written as: bold `**`, italic `*`, strikethrough `~~`, code backtick, maths `$`; underline `<u>`, superscript `<sup>`, subscript `<sub>`, highlight `<mark>`; colours `<span style>`.
- Hyperlink: selection becomes `[text]()` with the caret in the address. Image: `![]()` and the image selector opens.
- Clear Formatting removes every inline format in the range.

### 5.9 Copy, cut, paste

| Command | text/plain | text/html |
| --- | --- | --- |
| Copy, Cut | Markdown source of the selection | empty |
| Copy As Rich Text | Markdown source | rendered HTML |
| Copy As HTML | HTML source | empty |
| Copy with an image selected | the image's Markdown | image tag, plus the picture itself as a bitmap |

Parts of a list, quote or table are copied with their structure. With nothing selected the clipboard is left alone.

Paste (Ctrl+V), in this order:

1. An image selected in the document is replaced by a pasted image.
2. An http(s) address over selected text in one block → `[selected text](address)`. Not when the selection cuts through code, links or images.
3. An image file or bitmap → image; the preference `imageInsertAction` decides (5.11).
4. HTML → converted to Markdown (sanitised first; first table row becomes the header; merged cells are filled with empty ones). A lone address that is copied as a link gets the title of the page as its text: the page is fetched, 1.5 s and 1 MB at most; without an answer it stays a plain address.
5. Text → parsed as Markdown and inserted as blocks; the first paragraph joins the caret line, list items join a list of the same kind, a heading joins a non-empty line as text.
6. Text that is one block-level HTML element → HTML block.

Special targets: in a code block the text goes in literally; in the language field only the first line; in a table cell line breaks become `<br/>`; between the brackets of `[text]()` only the address of a pasted link is taken.

Paste as Plain Text (Ctrl+Shift+V): clipboard text read as Markdown; no HTML conversion, no page titles, no images.

### 5.10 Block commands (Paragraph menu, quick insert, front menu)

- An empty block is converted in place. A block that cannot become the wanted type stays and the new block is inserted below it (table, code, maths, HTML, rule, diagram).
- The same type again: back to paragraphs; for lists and quotes the content is unwrapped, nothing is lost.
- A list type inside another list converts the whole list; numbering starts at 1, new task items are unchecked.
- Selection over several blocks: list types wrap every block as an item, Quote wraps them all, Code Fences joins their Markdown in one code block.
- "Paragraph" changes only the inner block at the caret; "Reset Paragraph" (palette) unwraps the outermost block.
- Promote: paragraph → H6 → … → H1. Demote: H1 → … → H6 → paragraph.
- Front Matter goes to the document start, only if there is none.
- Loose List Item toggles blank lines between the items of the whole list.
- Duplicate, Create Paragraph and Delete Paragraph act on the outermost block; "Insert Paragraph Before / After" of the context menu stays inside the list item or quote.

### 5.11 Images, drag and drop

Image action after paste, drop or choosing a file (`R/components/editorWithTabs/editor.vue`, `R/util/fileSystem.ts`, `D/main/ipc/uploader.ts`):

- Use absolute path: the path is written; a bitmap without a file is stored in the global image folder.
- Copy to folder: file copied to the global folder, or to the relative folder (`assets` next to the document or in the project root, `${filename}` allowed) when `imagePreferRelativeDirectory` is on and the document is saved; relative path written; equal content is stored once (name by hash).
- Upload to cloud: PicGo or own script; if it fails the file is copied to the global folder with a warning. If the service returns a deletion address a notice offers to copy it.

Dropping an image file or an image from a browser: a line shows the place, the image becomes a new paragraph above or below the block under the mouse. If the document is unsaved and relative folders are on, a dialog "Save document to use a relative image directory" comes first.

Dragging selected text (`M/editor/dragDropText.ts`): moves it to another place in the document, with Ctrl copies it; Esc cancels; only for a selection inside one block; not into maths, images or the heading marker.

Dropping files on the window: 7.4. Dragging blocks: 4.2, table rows and columns: 4.7.

### 5.12 Source Code Mode (`R/components/editorWithTabs/sourceCode.vue`)

CodeMirror with Markdown and TeX highlighting, line wrap, active line marked, line numbers (`sourceCodeLineNumbers`), text direction, own undo history; caret, scroll position and outline are carried over in both directions; the outline and the word count work. Not available there: format and paragraph commands, table dialog, floating tools, context menu, **Find and Replace** (the bar is not mounted). Not possible together with Reading Mode.

### 5.13 Reading Mode (`M/editor/readOnly.ts`)

Per tab. No typing, cut, paste or drop; selection, copy, find, export work. A plain click opens links (300 ms after the click, so a double click can select) and shows images in the viewer; Tab moves between links, Enter opens. Own context menu (11.5). Autosave paused; unsaved changes are kept.

### 5.14 Links (`D/main` handler of `mt::format-link-click`, `R/store/editor.ts`)

Ctrl+click: `#anchor` scrolls to the heading or to an element with that id; http(s) opens the browser; a local Markdown file opens in the app (with its `#anchor`); any other file opens with its system program, after a warning "Potentially unsafe file" for programs and scripts.

## 6. Syntax

Sources: `W/MARKDOWN_SYNTAX.md`, `M/inline/parser/rules.ts`, `M/state/markdownToState.ts`, `M/config`. CommonMark + GFM base. "Off" = needs the named preference.

| Element | Forms | Default |
| --- | --- | --- |
| Headings | `#` 1–6, closing `#`s, setext `===` / `---` | on |
| Line breaks | soft (shown as a break, as a space with `softNewlineAsSpace`), hard (two spaces or `\`) | on |
| Emphasis | `*` `_` `**` `__` `~~`; relaxed limits for Chinese, Japanese, Korean (`cjkEmphasis`) | on |
| Code | inline; fenced with backticks or tildes (length kept); indented | on |
| Links | inline with title, reference, `<auto>`, bare http(s), ftp, www and e-mail | on |
| Images | inline, reference, `<img>` with width and alignment | on |
| Quotes | `>` nested; fenced `>>>` | on; `multilineBlockquote` off |
| Alerts | `> [!NOTE]`, TIP, IMPORTANT, WARNING, CAUTION | `githubAlerts` off |
| Lists | `- * +`, `1.` `1)`, tasks `[ ]` `[x]`, nested, tight / loose; ordered tasks | on |
| Fancy lists | `a.` `A.` `i.` `I.` `(1)` `(a)` `#.`; outline order I → A → 1 → a → i → (1) → (a) | `fancyLists` off |
| Tables | alignment `:-` `:-:` `-:`, `\|` in cells, `<br/>` | on |
| Rules | `***` `---` `___` | on |
| HTML | inline and blocks, sanitised; `<u> <mark> <sub> <sup> <kbd> <ruby> <span style>` and others rendered | `isHtmlEnabled` on |
| Escapes, entities | `\*`, `&copy;` | on |
| Emoji | `:name:` | on |
| Super / subscript | `^a^`, `~a~` | `superSubScript` off |
| Highlight | `==a==` | `highlightSyntax` off |
| Inline diff | `{+a+}` `[+a+]` `{-a-}` `[-a-]` | `inlineDiff` off |
| Footnotes | `[^id]`, `[^id]: text` | `footnote` off |
| Maths (KaTeX) | `$a$`, `$$a$$`, block `$$` | `texMathDollars` on |
| | dollar + backtick, `math` fence | `texMathGfm` off |
| | `\(a\)`, `\[a\]` | `texMathSingleBackslash` off |
| | `\\(a\\)`, `\\[a\\]` | `texMathDoubleBackslash` off |
| Front matter | `---` YAML, `+++` TOML, `;;;` JSON, `{ }` JSON | on |
| Diagrams (code fence) | `mermaid`, `plantuml` (needs the server), `vega-lite`, `flowchart`, `sequence` | on |
| Table of contents | `[TOC]` on its own line | export only |
| Code highlighting | Prism languages, by the first word after the fence | on |
| Anchors | GitHub-style heading slugs, `<a id="x">` | on |

`$` rules: no space after the opening and before the closing `$`, no digit behind it, so "$13B to $24B" stays text. Untouched blocks are written back as they were read (markers, fence length, underline length).

## 7. Export and import

Sources: `R/components/exportSettings/*`, `R/util/{exportHtml,pdf}.ts`, `D/main/menu/actions/file.ts`, `D/main/utils/pandoc.ts`, `W/EXPORT*.md`.

### 7.1 Dialog "Export Options"

One dialog for HTML, PDF and Print; the settings are remembered. The export is refused onto the source file itself. After it: a notice, a click shows the file in its folder.

| Tab | Option | Values, default | HTML | PDF | Print |
| --- | --- | --- | --- | --- | --- |
| Page | The page title | text | x | | |
| | Page size | A3, **A4**, A5, US Legal, US Letter, Tabloid, Custom | | x | |
| | Width / Height in mm | custom only, from 100; 210 × 297 | | x | |
| | Landscape orientation | off | | x | |
| | Page margin in mm | top 20, bottom 20, left 15, right 15; 0–100 | | x | x |
| Style | Overwrite theme font settings | off; opens the next three | x | x | x |
| | Font family | theme font | x | x | x |
| | Font size | 8–32 px, 14 | x | x | x |
| | Line height | 1.0–2.0, 1.5 | x | x | x |
| | Auto numbering headings | off; numbers H2–H6 as 1., 1.1. … | x | x | x |
| | Show front matter | off | x | x | x |
| Theme | Theme | Academic, **GitHub (Default)**, Liber, own CSS files from `<data folder>/themes/export/` (name from a first-line comment) | x | x | x |
| Header & Footer | Header type, Footer type | None, Single cell, Three cells | | x | x |
| | Left / Main / Right text | text, HTML allowed | | x | x |
| | Customize style | off; then Allow styled text (line under / above), Font size 8–20, 12 | | x | x |
| Table of Contents | Title | "Table of Contents" | x | x | x |
| | Include level-1 headings | on | x | x | x |

The table of contents appears only where the document has a `[TOC]` line.

### 7.2 Results

- HTML: one styled file; maths and diagrams already rendered; relative links to local files are made absolute. There is **no** separate "plain HTML" export in this version (use Copy As HTML).
- PDF: with backgrounds, bookmarks from the headings, tagged; no page break right after a heading.
- Print: the system print dialog.
- Diagram as SVG or PNG: 4.17.

### 7.3 Pandoc conversion

Menu Convert with Pandoc (1.1), needs Pandoc in the path or `MARKTEXT_PANDOC`. The active Markdown extensions are passed on. Word, ODT, RTF, EPUB embed pictures; the text formats link them (notice tells so). Pandoc warnings are shown, five at most.

### 7.4 Import

Menu Import: html, docx, odt, latex, tex, ltx, rst, rest, org, wiki, dokuwiki, textile, opml, epub → new untitled tab with Markdown. Without Pandoc a message. Dropping files on the window ("Import or Open"): Markdown files open, one file of the other types is imported.

## 8. Files and windows

Sources: `D/main/app/index.ts`, `D/main/cli/*`, `D/main/filesystem/*`, `D/main/applicationState/sessionHost.ts`, `R/store/editor.ts`, `R/components/{editorWithTabs,sideBar,titleBar}/*`, `packages/desktop/electron-builder.yml`, `W/{BASICS,CLI,ENVIRONMENT}.md`.

### 8.1 File types

Opened and shown as documents: markdown, mdown, mkdn, md, mkd, mdwn, mdtxt, mdtext, mdx, text, txt. Other files appear pale in the tree and do not open. Registered with Windows by the installer: md, markdown, mmd, mdown, mdtxt, mdtext (so **not** txt).

### 8.2 Saving

- Ctrl+S without a path = Save As, suggested `Documents\<title>.md`.
- If the file on disk changed since it was read: question "File exists …" Replace / Cancel.
- Autosave (`autoSave`): `autoSaveDelay` after the last change, only for files with a path, not in Reading Mode, not while a change on disk is unresolved.
- Closing a changed tab, window or the app: "Save changes" with the list of files: Save / Don't Save / Cancel.
- Save All and Close All in the side bar list.
- Move To, Rename: move the file on disk, ask before replacing, all references in the app follow.

### 8.3 Changes from outside

- No own changes: reloaded silently; scroll position stays, one undo brings the old text back.
- Own changes: bar "… has been changed on disk. Do you want to reload it?" OK / close; autosave waits.
- Same content as known: ignored.
- Deleted: bar "… has been removed on disk.", the tab stays as unsaved.
- Network paths are polled; `watcherUsePolling` forces it.

### 8.4 Encoding, line ends, last line

- Order on opening: byte order mark (UTF-8, UTF-16 LE / BE) → valid UTF-8 → guess (`autoGuessEncoding`) → default. Saved in the same encoding, with the mark if there was one. A text that does not fit the encoding is not saved, with a message.
- 36 encodings: UTF-8; UTF-16 BE / LE; UTF-32 BE / LE; ISO 8859-1, -2, -3, -4, -5, -6, -7, -8, -9, -10, -13, -15; Windows 1250, 1251, 1252, 1253, 1254, 1255, 1256, 1257; CP866; KOI8-R; KOI8-U; GB2312; GBK; GB18030; Big5; Big5-HKSCS; Shift JIS; EUC-JP; EUC-KR.
- Line ends: found on opening, kept on saving. Mixed: made equal with a notice. `autoNormalizeLineEndings`: always LF.
- Last line: `trimTrailingNewline`; "Preserve" = as found in the file.
- Changing encoding, line end or last line by command works on the next save and does not mark the tab as changed.

### 8.5 Start, windows, command line

- One running instance; a second start hands its paths over. A folder that is open already brings its window to the front. A file goes to the window that fits best (same project, then files of the same folder) or to a new window (`openFilesInNewWindow`).
- Start-up action and three restore switches: 3.4. The session (windows, tabs, unsaved and untitled text, side bar, outline, caret, scroll, folded headings) is stored continuously and survives a crash.
- `marktext [options] [path …]`: `-n` / `--new-window`, `--read-only`, `--safe` (no custom keys), `--user-data-dir <dir>`, `--disable-gpu`, `--disable-spellcheck`, `--debug`, `-v` / `--verbose`, `--version`, `-h` / `--help`. `file://` addresses work. A missing `.md` in an existing folder opens as a new file, created on the first save.
- Portable: a folder `marktext-user-data` next to the program holds all data.
- Environment: MARKTEXT_PANDOC, MARKTEXT_RIPGREP_PATH, MARKTEXT_DEBUG, MARKTEXT_DEBUG_KEYBOARD, MARKTEXT_ERROR_INTERACTION.
- Ctrl+mouse wheel: zoom 50–200 % in steps of 12.5 %.

### 8.6 Recent files

Files and folders together, 12 in the menu; missing ones are dropped, those on a disk that is not connected stay; clear all or remove one (palette).

### 8.7 Tabs (`tabs.vue`)

"+" at the end; click selects, middle click or × closes, wheel scrolls the row, drag reorders; dot = unsaved, lock = Reading Mode, italic = preview tab. Preview tab: one click in the side bar opens a file in it and the next click replaces it; a change or a double click keeps it. After closing, the tab at the same place becomes active. No tabs: "You have no tabs open." with the button New File.

### 8.8 Side bar (`sideBar/*`)

Column left of the text, width by dragging (from 220 px, 280 at first). Header: "Files" and a Search button (opens 9.2). Footer: Settings, Add Folder….

- **Opened files**: list, reorder by dragging, resizable, collapsible, Save All, Close All.
- **Folders**: one or more roots, each collapsible; Retry and Remove from Sidebar; empty project: "Create File".
- Files: click = open (preview), double click = keep. Folders: click = open / close.
- New File, New Directory: name typed in the tree; `.md` is added unless the name has a document extension (8.1); an existing name is refused; the new file opens. Enter or a click elsewhere accepts the name.
- F2 or Enter = rename in place (name without extension preselected); Delete = move to the recycle bin after a question.
- Cut, copy, paste of files and folders; a copy in the same folder is named "name (copy).md", "name (copy 2).md" …
- Drag files and folders into other folders of the same root: question "Move …?", target folder opens after 0.7 s, list scrolls at the edges, never overwrites, open tabs follow.
- Active file is revealed (`autoRevealInSidebar`); sorting and exclusion by preferences; `node_modules` and `*.asar` never shown.

### 8.9 Outline (`outline.vue`, `toc.vue`)

Own column left or right of the text (180–600 px, by mouse or arrow keys, Home, End). Closed: a button at the edge; mouse over shows the outline floating. Tree of headings with their inline formats, folded per document, "Collapse all" / "Expand all", click scrolls to the heading, the current heading is marked and kept in view, "No headings" when empty. Works in Source Code Mode.

### 8.10 Title bar (`titleBar/*`)

Menu button, path as breadcrumb, file name, dot when unsaved, window buttons. Counter at the left: click changes between words, paragraphs, characters, characters with spaces; mouse over opens "Document statistics": the four counts (with a selection: selected / all), switch Reading Mode, Created, Modified.

### 8.11 Other

Notices for the app, a bar below the text for messages of one tab (OK, close; one at a time); update check (Help); 14 interface languages, switched live; themes and own CSS live; full screen; always on top; text direction left or right.

## 9. Find

### 9.1 In the document (`R/components/search/index.vue`, `M/utils/search.ts`)

Bar at the top right: arrow (opens the replace line), field, "n / total", Case Sensitive, Select whole word, Use query as RegEx, previous, next, close. Replace line: field, Replace All, Replace Single.

- Opens with the selected text (one line) in the field; searches while typing (150 ms); all matches marked, the current one stronger.
- Keys: Ctrl+F, Ctrl+R, F3, Shift+F3; in the field Enter next, Shift+Enter previous, Tab to the replacement, Shift+Tab back; in the replacement Enter = replace one; Ctrl+Alt+Enter = replace all; Ctrl+Down = back into the text; Esc closes.
- Regular expressions: replacement knows `$0`, `$1` … `$99`, `\$` for a dollar. Messages for an invalid expression and for one that matches nothing but an empty string.
- Searches block by block, so no match over a paragraph end; searches the Markdown source of the blocks.
- No replace in Reading Mode. Not available in Source Code Mode.

### 9.2 In folders (`R/components/sideBar/{search,searchResultItem}.vue`)

Ctrl+Shift+F: view in the side bar. Field with the same three switches, starts while typing, searches all roots with ripgrep in document files only (8.1); respects `.gitignore` and the `search…` preferences (3.8).

- Result: "{n} matches in {m} files"; per file name, folder, count; 10 lines each, "Show more matches" adds 15 (Ctrl+click: all); files with more than 20 matches start closed.
- Click on a line opens the file with the match selected.
- Cancel button for long searches, "Searched limited to first 100 results" when too many files match, "Back to files", "No results found.", "Some folders could not be searched.", without a folder "Add Folder…".
- No replace in folders.

## 10. Spelling

Sources: `D/main/spellchecker/index.ts`, `D/main/contextMenu/editor/spellcheck.ts`, `R/spellchecker`, `W/SPELLING.md`.

- Off by default. Hunspell dictionaries of Chromium, one language at a time, downloaded when needed.
- Red underline (can be hidden); suggestions, Add to Dictionary, Change Language..., Edit Dictionary... in the context menu (11.1).
- Change Language... / palette "Switch Language": this session only; the default is in the preferences.
- Personal dictionary: list with Delete in the preferences; no import.
- No "Ignore", no grammar check, no automatic language detection on Windows. `--disable-spellcheck` turns it off fully.

## 11. Context menus

### 11.1 Text (`D/main/contextMenu/editor/index.ts`)

1. Spelling... ▸ (only with spell checking on): Change Language...; on a misspelled word: Add to Dictionary, ---, suggestions; else Edit Dictionary...
2. ---
3. Insert Paragraph Before; Insert Paragraph After
4. ---
5. Cut; Copy; Paste
6. ---
7. Copy As Rich Text; Copy As HTML; Paste as Plain Text

Cut, Copy and both Copy As are grey without a selection. No menu on images and in Source Code Mode. (mac: Look Up first.)

### 11.2 Tab (`R/contextMenu/tabs`)

Enter Reading Mode / Switch to Edit Mode; ---; Close; Close others; Close saved tabs; Close all tabs; ---; Rename; Copy path; Show in folder; Show in Side Bar. The last four are grey for an unsaved document.

### 11.3 File or folder in the side bar (`R/contextMenu/sideBar`)

New File; New Directory; ---; Copy; Cut; Paste (grey with an empty clipboard); ---; Rename; Move To Trash (asks); ---; Copy Path; Show In Folder.

### 11.4 Root folder in the side bar

New File; New Directory; Paste; ---; Copy Path; Show In Folder; ---; Remove from Sidebar. When the folder is unavailable: Retry; ---; and the last three. Also with the menu key or Shift+F10.

### 11.5 Text in Reading Mode (`R/components/editorWithTabs/editor.vue`)

Copy; Copy As Rich Text; Copy As HTML; Select All; on a link Copy Link Address; on an image View Image.

### 11.6 Blocks and tables

No right-click menu; their menus are floating tools: front menu 4.3, row and column menu 4.7, image toolbar 4.9.

## Not verified

- 4.16: no other file of the engine mentions `data-tooltip`, so the tooltip looks unused; not proven.
- Everything about menus of macOS and Linux beyond the "mac" marks.
- Nothing here was tried in the running program; everything is read from source, texts from the English language file.
