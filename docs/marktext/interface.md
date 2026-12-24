# MarkText: how the interface is built (Windows)

Read from github.com/marktext/marktext (MIT) on 2026-12-24. Arrangement, sizes and behaviour only; no code or artwork to copy.

There are two generations. They share colours, text styles, dialogs and the title bar idea; the side bar differs.

| Name here | Versions | Side bar |
|---|---|---|
| **Classic** | up to v0.22.0 (values below: v0.22.0; "0.17" = v0.17.1, the version most people know) | 45 px icon strip + panel (files / search / contents) |
| **New** | v0.23.0, v0.24.0 (2026-12-01), branch `develop` @ b354187 | no icon strip; one files panel; contents ("outline") is a separate column beside the text |

README and docs screenshots still show Classic. For a "looks like MarkText" rebuild use Classic's frame plus New's details (both given).

Path prefixes: `R` = `packages/desktop/src/renderer/src`, `D` = `packages/desktop/src`, `M` = `packages/muya/src` (editor engine), `O` = `src/renderer` at tag v0.17.1. No prefix note = New/`develop`.
Marks: **?** = not verified in the source. All sizes CSS px at 100 % zoom. `$name` = theme variable (section 2).
Several controls come from the Element Plus library; where MarkText does not override it, the library default is quoted from general knowledge and marked "? (EP)".

---

## 1. Sketches

### 1.1 Main window, Classic (1200 x 800 default)

```
x=0   45            280                                                        W-138  W-92  W-46  W
+------+-------------+--------------------------------------------------------+------+-----+-----+ y=0
| =  W 2959          |        * folder > folder > folder > File.md            |  _   | [ ] |  x  | title bar 32
|      |             +-----------------+--------------+-+---------------------+------+-----+-----+ y=32
|[file]| v Opened    | File.md       x | Other.md   o |+|                                        | tabs 28 (0.17: 35)
|      |   files     +-----------------+--------------+-+----------------------------------------+ y=60
|[find]|   * File.md |                                                                          |
|      | v project   |              .---- text column, centred, max 750 (800 light) ----.       |
|[ H ] |   > assets  |              |                                                    |      |
|      |   > dev     |        [H1]  |  Heading 1                                         |      |
|      | |  File.md  |              |  Paragraph text, Open Sans 16 / 1.6                |      |
|      |    Other.md |              |  +----------------------------------------------+  |      |
|      |             |              |  | code block                                   |  |      |
|      |             |              |  +----------------------------------------------+  |      |
|      |             |              |  | quote                                            |      |
|      |             |              '----------------------------------------------------'     #| scroll bar 8 (0.17: 12)
|      |             |                                                                         #|
|[gear]|             |  [ coloured message strip, only when needed ]                            |
+------+-------------+--------------------------------------------------------------------------+ y=800
 strip   panel        ^ 3 px drag edge                                    no status bar
 45      min 175
```

### 1.2 Main window, New (v0.24): what changes

```
+--------------------+-----------+----------------------------------------------+------+-----+----+
| =  Words 2,959     |          * folder > File.md                              |  _   | [ ] | x  | 32
+--------------------+-----------+----------------------------------------------+------+-----+----+
| Files          [Q] | tab | tab | +                                                               | 28
| v Opened files     +-----------+----------------------------------------------------------------+
|     * File.md      | [<<] Table Of Contents  [=] |                                              |
| ================   |   v Heading 1               |          text column                         |
| v project          |     v Heading 2             |                                              |
|   > assets         |       Heading 3             |                                              |
|   [m] File.md      |                             |                                              |
|                    |                             |                                              |
| [gear]         [+] |  outline 220 (180..600)     |                                              |
+--------------------+-----------------------------+----------------------------------------------+
 side bar 280 (220..W-320)
```

First start of New: side bar hidden, tab bar hidden, outline visible at the left (`D/shared/applicationState/defaults.ts`).

### 1.3 Preferences window (950 x 650, New)

```
+-------------------------+--------------------------------------------------------------+-----+ y=0
|                         |                                                     (drag)   |  x  | 32
|       Preferences       | General                                     <- h4, 18 / 500  +-----+
|  [Q Search preferences] |                                                                    #
|                         | Language                                    <- h6, 15 / 500        #
|| [o] General            |   Interface language                        [ English        v ]   #
|  [o] Appearance         |                                                                    #
|  [o] Editing            | Window                                                             #
|  [o] Files & saving     |   Open files in new window                                   (o )  #
|  [o] Markdown           |     small italic note, 12                                          #
|  [o] Images & export    |                                                                    #
|  [o] Keyboard shortcuts | Sidebar and table of contents                                      #
|                         |   Default table of contents position        [ Left           v ]   #
+-------------------------+--------------------------------------------------------------------+ y=650
 220                       side padding 40                               control column 42 %
```

0.17: same frame, side bar 320 wide; rows 50 high, 18 px text, 28 px icons; settings stacked (label above control, slider 300 wide, switch with "On/Off" word).

---

## 2. Theme variables

Source: `R/assets/styles/index.css` (Light = base), `R/assets/themes/*.theme.css` (overrides), `R/util/theme.ts` (switching), `M/assets/styles/index.css` (engine's kebab-case twins).

### 2.1 Roles and base (Light) values

| Variable | Light | Used for |
|---|---|---|
| themeColor, themeColor10..90 | `#21b56f` (rgb 33 181 111) + alpha steps | accent: active icon, current file, active tab line, quote bar, links, checked boxes, primary buttons |
| highlightThemeColor | = themeColor | unsaved dot, active opened file, prefs active bar (One Dark: gold `#e2c08d`) |
| focusColor | = themeColor | input focus border, selection outline |
| highlightColor | accent, alpha .4 | search hits, `==mark==` |
| selectionColor | rgba(0,0,0,.1) | source mode, checked-box glow. WYSIWYG selection in Light is the engine's own rgba(45,170,219,.3), because Light does not override it |
| editorBgColor | `#ffffff` | text area, title bar right of side bar, prefs content |
| editorColor | `#4d4d4d` | body text |
| editorColor80 / 60 / 50 / 40 / 30 / 10 / 04 | `#333` `#666` `#808080` `#999` `#b3b3b3` `#e6e6e6` `#f7f7f7` | headings / – / quotes, inactive tabs / – / markers, hints / lines / hover fill |
| deleteColor | `#ff6969` | delete items, errors |
| iconColor | `#6b737b` | all icons |
| codeBlockBgColor | rgba(0,0,0,.03) | code blocks **and** inline code |
| inputBgColor | rgba(0,0,0,.06) | inputs |
| tableBorderColor | `#e5e5e5` | table grid |
| sideBarBgColor | rgba(242,242,242,.9) | side bar, prefs side bar |
| sideBarColor / TitleColor / TextColor | black .6 / 1 / .4 | normal / strong / weak side bar text |
| sideBarItemHoverBgColor | black .03 | row hover |
| itemBgColor | white .6 | active tab fill, side bar right border, count badge |
| floatBgColor | `#fff` | every popup, dialog |
| floatHoverColor | black .04 | popup row hover, scroll bar track |
| floatBorderColor | black .1 | popup borders |
| floatShadow | 0 0 0 1px rgba(15,15,15,.03), 0 3px 6px rgba(15,15,15,.04), 0 9px 24px rgba(15,15,15,.05) | popups (one soft triple shadow) |
| maskColor | rgba(232,232,232,.8) | dialog backdrop in 0.17; defined but unused in New |
| notification bg | primary = accent, info `#909399`, warning `#f80`, error `#ff6969`; text white | toasts, message strip |

Buttons (same file). Normal: bg `#fff`, 1px `#dcdfe6`, radius 5, padding 7 14; hover: faint vertical gradient `#f9f9f9`→`#f2f2f2`; active `#f0f0f0`; focus: 1px accent border. Primary: accent bg, white text, no border, shadow 0 0 8 rgba(0,0,0,.1), focus = inner dark 1px + outer accent 1px ring. Disabled: opacity .65, not-allowed cursor. Small: padding 5 8. Tiny: 13 px, padding 4 7. Grouped buttons share edges, only outer corners round.

Scroll bars: 12 wide (text area 8), square thumb `$editorColor30`, hover `$editorColor50`, track `$floatHoverColor` (dark themes: `$editorBgColor`). "Hide scrollbars" option removes them all.

Keyboard focus ring on icon buttons: 2px `$sideBarTitleColor`, inset, radius 3. Mouse focus shows nothing.

### 2.2 All 33 themes

Default: `light`. Names in the menu: `light` = Cadmium Light, `dark` = Cadmium Dark. The six Classic themes are in **bold**.
Sel = selection, Hi = search highlight (accent-like colour at the alpha shown).

**Light (10)**

| Theme | Editor bg | Text | Accent | Side bar | Active item | Float bg | Code bg | Sel | Hi |
|---|---|---|---|---|---|---|---|---|---|
| **light** | #ffffff | #4d4d4d | #21b56f | 242,242,242 .9 | white .6 | #ffffff | black .03 | black .1 (text: 45,170,219 .3) | accent .4 |
| **graphite** | #f7f7f7 | 43,48,50 .7 | #6886aa | #ececec | #e5e5e5 | #ededee | 104,134,170 .05 | black .1 | accent .4 |
| **ulysses** | #f3f3f3 | 101,101,101 .7 | #0c8bba | 245,245,245 .95 | 245,245,245 .6 | #ffffff | 12,139,186 .05 | black .1 | accent .4 |
| ayu-light | #fafafa | #575f66 | #399ee6 | #f5f5f5 | #e5e5e5 | #f0f0f0 | #f0f0f0 | 214,226,235 .8 | accent .3 |
| catppuccin-latte | #eff1f5 | #4c4f69 | #1e66f5 | #eaedf2 | #dce0e8 | #e6e9ef | #e6e9ef | 172,176,190 .5 | accent .3 |
| everforest-light | #fdf6e3 | #5c6a72 | #8da101 | #f8f3de | #ebe7cf | #f4f0d9 | #f4f0d9 | 230,226,204 .8 | accent .3 |
| gruvbox-light | #fbf1c7 | #3c3836 | #458588 | #f3e6bc | #e2d1a7 | #ebdbb2 | #ebdbb2 | 235,219,178 .6 | accent .3 |
| rose-pine-dawn | #faf4ed | #575279 | #907aa9 | #f6eee7 | #e9dfd7 | #f2e9e1 | #f2e9e1 | 242,233,222 .8 | accent .3 |
| solarized-light | #fdf6e3 | #657b83 | #268bd2 | #f5efdc | #e5dfcc | #eee8d5 | #eee8d5 | 238,232,213 .8 | accent .3 |
| tokyo-night-light | #d5d6db | #343b58 | #34548a | #d0d1d6 | #c8c9ce | #c8c9ce | #c8c9ce | 157,170,200 .4 | accent .3 |

**Dark (23)** (active item = float bg unless noted)

| Theme | Editor bg | Text | Accent | Side bar | Float / active / code bg | Sel | Hi |
|---|---|---|---|---|---|---|---|
| **dark** | #282828 | white .7 | #409eff | #232323 | #3f3f3f, code #424344 | 102,177,255 .3 | 102,177,255 .6 |
| **material-dark** | #34393f | 171,178,191 .8 | #f48237 | 39,45,52 .95 | #3c4650, active 71,78,86 .6, code #3f454c | white .2 | accent .4 |
| **one-dark** | #282c34 | #9da5b4 | #4d78cc (2nd: #e2c08d) | #24282f | #21252b, code #3a3f4b | #67769660 | #ffffff10 |
| ayu-dark | #0a0e14 | #b3b1ad | #39bae6 | #070a0e | #131721 | 27,38,51 .8 | accent .6 |
| ayu-mirage | #1f2430 | #cbccc6 | #ffcc66 | #1b1f2a | #272d38 | 52,68,88 .8 | accent .6 |
| catppuccin-mocha | #1e1e2e | #cdd6f4 | #89b4fa | #1b1b29 | #313244 | 88,91,112 .6 | accent .6 |
| cyberdream | #16181a | #ffffff | #5ea1ff | #121416 | #1e2124 | 45,48,53 .8 | accent .6 |
| dracula | #282a36 | #f8f8f2 | #bd93f9 | #242631 | #44475a | 68,71,90 .8 | accent .6 |
| everforest-dark | #2d353b | #d3c6aa | #a7c080 | #2a3137 | #343f44 | 67,76,64 .8 | accent .6 |
| gruvbox-dark | #282828 | #ebdbb2 | #83a598 | #222424 | #3c3836 | 146,131,116 .4 | 250,189,47 .6 |
| horizon-dark | #1c1e26 | #d5d8da | #e95678 | #191b22 | #232530 | 45,48,59 .8 | accent .6 |
| kanagawa | #1f1f28 | #dcd7ba | #7e9cd8 | #1a1a22 | #2a2a37 | 43,51,68 .8 | accent .6 |
| monokai-pro | #2d2a2e | #fcfcfa | #ffd866 | #272428 | #403e41 | 73,72,62 .8 | accent .6 |
| nightfox | #192330 | #cdcecf | #719cd6 | #161e2a | #212e3f | 42,55,72 .8 | accent .6 |
| nord | #2e3440 | #d8dee9 | #81a1c1 | #2b313c | #3b4252 | 76,86,106 .6 | accent .6 |
| oxocarbon-dark | #161616 | #f2f4f8 | #78a9ff | #111111 | #262626 | 57,57,57 .8 | accent .6 |
| palenight | #292d3e | #a6accd | #82aaff | #252939 | #32374d | 113,124,180 .4 | accent .6 |
| rose-pine | #191724 | #e0def4 | #c4a7e7 | #161421 | #1f1d2e | 38,35,53 .8 | accent .6 |
| rose-pine-moon | #232136 | #e0def4 | #c4a7e7 | #1f1d2f | #2a273f | 57,53,82 .8 | accent .6 |
| solarized-dark | #002b36 | #839496 | #268bd2 | #00242e | #073642 | 7,54,66 .8 | accent .6 |
| synthwave-84 | #262335 | #ffffff | #ff7edb | #221e2f | #34294a | 52,41,72 .8 | accent .6 |
| tokyo-night | #1a1b26 | #c0caf5 | #7aa2f7 | #181822 | #24283b | 41,46,66 .8 | accent .6 |
| tokyo-night-storm | #24283b | #c0caf5 | #7aa2f7 | #1f2130 | #1f2335 | 52,59,88 .8 | accent .6 |

Pattern of dark themes (checked in dark, nord): side bar text = text colour at .6 / title .8 / weak .4; row hover .03; float hover .04; float border black .05; icon .56; alphas 80/60/50/40/30/10/04 of the text colour for the grey steps. The side bar is slightly **darker** than the editor in every theme but Ulysses. Floats: slightly **lighter** than the editor in dark themes (exceptions: One Dark, Tokyo Night Storm), white or slightly darker in light ones.

Lines between areas. Light: none visible (side bar border is white .6); the tab strip has a shadow 0 0 9px 2px black .1 instead. Dark: side bar right border and tab strip bottom border 1px `#1d1d1d`, no tab shadow. One Dark: same with `#181a1f`. Nord `#252a34`. Ayu Light `#dbdbdb`. Graphite: tab strip bg `#f3f3f3`, bottom line `#ddd`. Material Dark: no line, keeps the tab shadow. Ulysses: 1px `#e5e5e5` between tabs. Line colours of the other themes: ? (same structure as nord assumed).

Per-theme shape changes (keep if themes are to feel authentic):
- **One Dark**: active tab marked by a 2px line at its **left** edge (`#4d78cc`), tab bordered 1px `#181a1f`; dialog radius 6, bg `#252830`; button gradients.
- **Graphite**: active-tab line on **top**; bordered left/right.
- **Ulysses**: headings centred in accent colour; quote = filled `#e9e9e9` box without bar; list bullet = 5 x 2 dash; rule is half width, centred.
- One Dark, Graphite, Ulysses: task boxes are 16 px **squares**, radius 2, that turn from -90° to 0° when checked.
- Heading colours: Light and Dark use one grey for all six; most others give each level its own colour (e.g. Material Dark: orange, cyan, violet, green, yellow, blue).

Theme switch is instant, no fade. "Follow system appearance" (off by default) picks a light and a dark theme separately.

---

## 3. Window and title bar

Source: `D/main/config.ts`, `D/main/windows/editor.ts`, `R/pages/app.vue`, `R/components/titleBar/index.vue`, `documentStatistics.vue`.

- Window: 1200 x 800, min 550 x 350, no OS frame. Window background is painted in the theme's editor colour before content loads (no white flash). Option "Title Bar Style: Native" restores the OS frame and menu bar (restart needed).
- Layout: row [side bar | column [title bar 32 / tabs / body]]. The title bar is a **transparent** layer across the whole width, above both, so side bar colour reaches the top edge and there is no line under the title.
- Whole bar drags the window; top 1px is not draggable, so the edge stays resizable. Double click maximises (OS behaviour for a drag area).

| Part | Place and size | Look | States / actions |
|---|---|---|---|
| Menu button | far left, padding 10; the glyph "☰" (three lines), 16 px ? | `$sideBarColor`, no background | click: the full application menu pops up as a native OS menu at (23, 20). No hover style. New: keyboard focus ring |
| Word counter, Classic | right of the menu button; 14 px, line 24, padding 0 5 + 2 5 | "W 2959", very pale `$editorColor30` | hover: bg `$sideBarBgColor`, text `$sideBarTitleColor`, radius 3, 0.25 s. Click cycles W words → P paragraphs → C characters → A all. With a selection: "total / selected". Hover tip: four rows of 28 |
| Word counter, New | gap 8 after the menu button; 13 px, height 24, padding 0 8, radius 6 | "Words 2,959", `$editorColor50` | hover: same colours, 0.2 s; click cycles; selection shows "selected / total". Hover opens a card: width 280, padding 18, radius 14, 1px `$floatBorderColor`, `$floatShadow`: heading 12/600 capitals spaced .04em; rows 38 high, 14 px, numbers right, tabular; divider; Reading Mode switch; divider; Created / Modified |
| Title | centred on the **window** (not on the text); side padding 142 (New 190); 14 px, line 32 | up to 3 parent folders separated by a 12 px chevron, then the file name. All the same colour | window active `$editorColor`, inactive `$editorColor50`, 0.4 s fade. Long paths are cut from the **left**, name stays. No document: "MarkText". Click on name renames only on macOS |
| Unsaved dot | 8 px circle, 4 px left of the path | `$highlightThemeColor`, opacity .7 | space is always reserved, so the title does not jump; hidden in an inactive window |
| Window buttons | right, three of 46 x 32; glyph 10 x 10, 1px thin | black (dark themes white) | hover: black .1 (dark: white .05); close: rgb(228,79,79) with white cross. No transition. Hidden in full screen |

Icon tips (New, `R/components/iconTooltip`): own style, not the OS tip: 12 px, padding 4 8, radius 3, 1px border, `$floatShadow`, below the button, delay 500 ms, no arrow, Esc hides.

**Application menu** (`D/main/menu/templates`): File, Edit, Paragraph, Format, Window, Theme, View, Help. Native menus with shortcuts at the right and check marks for active block / format / mode. Notable content:
- File: New Tab, New Window | Open File, Open Folder, Add Folder, Open Recent (12 + search + clear) | Save, Save As, Auto Save ✓ | Move To, Rename | Import, Export (HTML, PDF), Print | Preferences | Close Tab, Close Window | Quit.
- Paragraph: Heading 1–6 | Promote, Demote | Table, Code Fences, Quote, Math, HTML | Ordered, Bullet, Task | Loose List Item | Paragraph, Horizontal Rule, Front Matter.
- View: Command Palette | Reading Mode, Source Code Mode, Typewriter Mode, Focus Mode | Toggle Sidebar, Toggle Tabbar, Show Table of Contents, Reload Images.
- Theme: Follow system | Light Themes ▸ | Dark Themes ▸ (radio lists).

**Main shortcuts on Windows** (`D/main/keyboard/keybindingsWindows.ts`): Ctrl+T new tab, Ctrl+N new window, Ctrl+O, Ctrl+Shift+O folder, Ctrl+S, Ctrl+Shift+S, Ctrl+W, Ctrl+P quick open, Ctrl+Shift+P palette, Ctrl+, preferences, Ctrl+J side bar, Ctrl+K contents, Ctrl+Shift+B tab bar, Ctrl+E source mode, Ctrl+Shift+G typewriter, Ctrl+Shift+J focus, Ctrl+Alt+R reading, F11 full screen, Ctrl+F, Ctrl+R replace, F3 / Shift+F3, Ctrl+Shift+F find in folder, Ctrl+Tab, Ctrl+1..0 tabs, Ctrl+PageUp/Down.

---

## 4. Side bar

### 4.1 Frame

| | Classic (`R/components/sideBar/index.vue` @ v0.22.0) | New (same path) |
|---|---|---|
| Width | 280 default, min 220, no maximum; 45 with the panel closed | 280, min 220, max window − 320 |
| Look | bg `$sideBarBgColor`, right border 1px `$itemBgColor`; full window height | same; content starts at y = 32 |
| Resize | 3 px strip on the right edge, `col-resize`; hover shows a 2px `$iconColor` line; follows the pointer live, width saved on release | same |
| Show / hide | Ctrl+J; appears at once, no slide | same |

### 4.2 Icon strip (Classic only)

- Column 45 wide, top padding 28 (0.17: 40). Cells 45 x 45, icon 18 x 18 centred, no gaps, no separators, same background as the panel.
- Top: **Files**, **Search**, **Contents** (0.17: stacked pages, magnifier, a capital "H"; v0.22: folder, magnifier, memo). Bottom: **Settings** gear, opens the Preferences window. (An older README shot also shows a Twitter bird there; gone.)
- Colours: `$sideBarIconColor`; active: accent colour. No background, no bar, no hover change, no tooltips.
- Click an inactive icon: that panel opens. Click the active icon: the panel closes to the 45 px strip; its width is remembered.

### 4.3 New: header and footer

Header: padding 4 8; "Files" 13 px, left inset 7; right a 28 x 28 search button (icon 18, radius 4, hover `$sideBarItemHoverBgColor`). Footer: gear at the left, "+" (add folder) at the right, same buttons.

### 4.4 Files panel (`tree.vue`, `treeFolder.vue`, `treeFile.vue`, `treeOpenedTab.vue`)

Text 14 px, `$sideBarColor`. Classic has an empty 35 px row first (clears the title bar).

**"Opened files" section**
- Header 30 high: chevron 12 px (`$sideBarTextColor`, turns 90° when open, 0.25 s ease-out) + 5 gap + label. On hover two icons appear at the right: Save All, Close All; hover accent.
- Rows 28 high, text inset 35, ellipsis, tooltip = full path. Active: text in `$highlightThemeColor`, no fill. Hover: fill `$sideBarItemHoverBgColor` and a 10 px close cross in the left gutter. Unsaved: 7 px dot at the same place; it gives way to the cross on hover (New: only when the pointer is on it).
- List height: Classic max 112 (0.17: 200), then scrolls. New: 4 rows = 112, resizable by a 4 px strip below when more than 4 files; arrow keys on the strip change by one row, Shift by four.
- Rows enter / leave: fade + slide 50 px left, 0.2 s. Drag reorders (same as tabs). Middle click closes (New). Right click = tab menu (New).
- The section can be switched off in Preferences.

**Folder tree**
- Root row: 30 high, chevron + folder name. New: several roots; each its own section.
- Rows 30 high. Left inset 15 + 6 per level (very shallow). Folder: chevron 12 `$sideBarIconColor` + name (0.17: folder picture instead of chevron). File: file-type icon + 5 gap + name.
- Current document: name in accent, plus a **2 px accent bar at the left edge** that grows from the middle to full height, 0.2 s ease.
- Selected row: fill accent .2, name `$sideBarTitleColor`, and 1px accent outline while the tree has focus; fill weakens to about half without focus. Hover fill `$sideBarItemHoverBgColor`.
- Files MarkText cannot open: opacity .75; click only selects.
- Order: folders, then files. Sort by modified (default), created or name.

| Action | Result |
|---|---|
| Click file | opens it; New: as a **preview** tab (name in italics, reused by the next click) |
| Double click file | New: keeps the tab and puts the caret in the text |
| Click folder / root | folds or unfolds |
| Right click | native menu: New File, New Directory | Copy, Cut, Paste | Rename, Move To Trash | Copy Path, Show In Folder. Root (New): New File, New Directory, Paste | Copy Path, Show In Folder | Remove from Sidebar |
| F2 or Enter | rename in place: input 22 high, radius 3, 1px accent; the stem is preselected; Enter or click away commits, Esc cancels |
| Delete | to the recycle bin after a question |
| Drag (New) | moves inside the same root; source row opacity .5, target folder gets hover fill + 1px accent outline; closed folder opens after 700 ms; list scrolls near its edges (32 px); asks before moving |

- Switching tabs scrolls the tree to the current file and unfolds its parents (option, on).
- Empty states: no folder: primary button "Open Folder" centred, with 100 bottom padding (0.17: 120 px illustration above it, 20 gap). Empty folder: "Empty project" + "Create File". New: "Loading folder…", "Folder unavailable".

### 4.5 Search in folder (`search.vue`, `searchResultItem.vue`)

- Input box: margin 8 left / right, 28 high, radius 4, 1px `$floatBorderColor`, bg `$inputBgColor`, 13 px text, placeholder "Find in Folder"; focus: accent border. Inside at the right three toggles (Aa, whole word, .*), cells 18–20 wide, icon 14; on = `$highlightThemeColor`. New: a back arrow (24 x 28) before the box; Esc also returns to files.
- Searches while typing. "Cancel" button only after 500 ms. Stops after 100 files with a message.
- Summary line 12 px, inset 15: "N matches in M files".
- Result group: padding 0 10 8; chevron, file name 12 px `$sideBarTextColor`, count badge at the right (10 px, 16 high, min 16 wide, radius 3, bg `$itemBgColor`); New: path below, 11 px, opacity .7. Over 20 matches: group starts closed. Shows 10, then "Show more matches" adds 15 (Ctrl+click: all).
- Match line: 13 px, inset 16, padding 2, one line with ellipsis; at most 6 characters before the hit; hit on `$highlightColor`, radius 1. Click opens the file and selects the match.
- No folder: message + primary button.

### 4.6 Contents

**Classic** (`toc.vue` @ v0.22.0): panel title "Table Of Contents" 16/600 `$sideBarTitleColor`, margin 37 top, 10 bottom, inset 25. Tree below.
**New** (`R/components/editorWithTabs/outline.vue`): a column between side bar and text (or at the right: option).
- Docked: 220 wide (180–600, 3 px resize strip, arrows ±10, Home/End), bg `$editorBgColor`, border 1px `$itemBgColor`. At its top: button "<<" 32 x 32 (icon 20, radius 5), title 13 px, and on hover a "collapse all" button.
- Undocked: only a 32 x 32 list icon at the text's top left corner (8 from the edge, 24 from the top). Hover shows the outline as a floating card: radius 8, shadow 3 4 16 black .1, fades and slides 8 px in 0.18 s, hides 150 ms after the pointer leaves. Click docks it (Ctrl+K).

Tree (both): rows 26 high + 8 top margin, 14 px ?, indent 10 per level, chevron at the left, ellipsis (word wrap optional); inline formatting of headings is kept (bold, code…). Hover: fill. Heading at the caret: accent text + fill, kept in view. Click: smooth scroll to the heading, 300 ms; click on the chevron only folds. "No headings" centred, 13 px (New).

---

## 5. Tab strip

Source: `R/components/editorWithTabs/tabs.vue`, `R/components/useTabReorder.ts`, `R/assets/styles/tabDrag.css`.

- **When it shows.** Hidden on first start. Classic: appears by itself when a second document opens, and stays. New: only by Ctrl+Shift+B / View menu. The choice is remembered.
- Under the title bar, over the text column only (not over the side bar). Height **28** (0.17: 35). Light: shadow 0 0 9 2 black .1. Dark: 1px bottom line.
- Tab: as wide as its name, max 280, padding 8 left, 28 right (Classic 8 / 8 with the cross inline); 12 px text `$editorColor50`, ellipsis, tooltip = path. No radius, no borders between tabs (Ulysses has).
- Active: fill `$itemBgColor` and a **2 px accent line along the bottom** (theme exceptions in 2.2). Text colour does not change.
- Hover: fill `$floatBgColor`; cross appears (12 px glyph, 20 x 20 hit area, radius 4, hover: accent + `$floatHoverColor`), 0.15 s.
- Unsaved: 6 px accent dot where the cross would be; it becomes the cross when the pointer is over it. (Classic: the active tab always shows the cross, never the dot.)
- Preview tab (New): italic name. Reading mode: lock icon before the name.
- "+" button, 28 x 28, right after the last tab, **invisible until the pointer is over the strip**.

Click: activate. Middle click: close. Wheel: scrolls the strip sideways (no arrows, no scroll bar); the active tab is scrolled into view. Drag (from 5 px of movement): tab follows at opacity .85 with `$floatShadow`, its place shown at .2, neighbours glide 150 ms ease-out, strip scrolls near its ends; dropping outside cancels.
Right click (native): Enter Reading Mode | Close, Close others, Close saved tabs, Close all tabs | Rename, Copy path, Show in folder, Show in Side Bar.
Closing an unsaved tab: OS question with Save / Don't Save / Cancel.

---

## 6. Text area

Source: `R/components/editorWithTabs/editor.vue`, `M/assets/styles/{index,blockSyntax,inlineSyntax}.css`.

### 6.1 Column and modes

- Column centred; max width **750** including padding (Light: 800, because Light does not override the engine default). Padding: New 74 left / 50 right (room for the block handle), top 20, bottom 100 % of the window height. 0.17: 50 / 50, bottom 100. Text itself is therefore about 626–676 wide. Preference "Maximum editor content width" takes px, ch or %.
- Body: Open Sans (then Clear Sans, Helvetica Neue, Arial), **16 px, line height 1.6**, `$editorColor`. Ranges: 12–32 px, 1.2–2.0. Code: DejaVu Sans Mono 14 px (12–28). Both fonts are bundled.
- Syntax marks (`**`, `#`, link addresses) are hidden and appear in `$editorColor30` only while the caret is inside that element. This is the main feature of the text area.
- Empty paragraph hint: "Type / to insert..." in `$editorColor30` (0.17: "Type @ to insert").
- Selection: `$selectionColor`, radius 2.
- **Focus mode**: every top-level block at opacity .25, the active one 1; 0.2 s.
- **Typewriter mode**: caret line held at 320 px from the top, 100 ms glide; extra padding above and below (about half a window).
- **Reading mode** (New): no caret, no block handles.
- **Drop a file** on the window: Import dialog (9.5). A text-drag preview follows at .75 opacity with a 2 px drop caret.

### 6.2 Text styles

| Element | Style |
|---|---|
| H1–H6 | bold, line 1.4, `$h1Color`…; 1.875 / 1.5 / 1.375 / 1.25 / 1.125 / 1 em = **30 / 24 / 22 / 20 / 18 / 16 px**; margin 16 above and below, all levels. No underline |
| Heading extras (New) | on hover at the left: fold chevron (18 box, −20), then the block handle, then copy-link (24 box, −67); opacity .6, hover 1, 0.2 s. Folding hides everything to the next heading of that level |
| Paragraph | margin 0.5em (8) above and below; margins collapse, so 8 between paragraphs |
| Quote | text `$editorColor50`; inset 30 left and right; **2 px accent bar** at x = 15, full height, square ends; no fill |
| GitHub alerts (option) | 4 px left border, padding 8 16, coloured title 600 with icon. Light: note `#0969da`, tip `#1a7f37`, important `#8250df`, warning `#9a6700`, caution `#d1242f` |
| Lists | indent 30; bullets disc → circle → square; markers `$listMarkerColor`; nested lists without margins |
| Task box | **round**, 18 px, 2px `$editorColor50` ring, 23 left of the text. Checked: accent fill, white tick, glow 0 3 12 `$selectionColor`; the item's text turns `$editorColor50`, not struck through. 0.2 s |
| Table | as wide as its content, grid 1px `$tableBorderColor`, cell padding 6 13, header bold, no fills or stripes. Selected cells: fill `$editorColor04`, accent outline |
| Code block | margin 1.5em above, padding 1em, 14 px / 1.6, bg `$codeBlockBgColor`, 1px `$editorColor10` (dark themes: no border), radius 3. Line numbers on by default: left padding 2.5em, digits at 80 % in `$editorColor30`. Long lines wrap by default |
| Code block, caret inside | the fence "```" appears above (−20) and below (−23) in `$editorColor30`; the language name, editable, 0.8em/600, at x = 30 on the upper fence line; small word "fenced" / "indented" at the lower right |
| Copy button | 24 x 24, upper right (.5em), appears on hover; after a click a tick in accent + small tip above |
| Inline code | 0.8em mono, padding .2em .4em, radius 3, bg `$codeBlockBgColor` |
| Links | `$linkColor` (accent in Light), underlined (seen in screenshots). Ctrl+click opens ? |
| Rule | 2 px **dashed** `$hrColor` line, full width; caret on it: the raw `---` |
| Bold / italic | `$strongColor` / `$emColor` (coloured in some themes) |
| Math block | centred, padding 1em; hover fill `$editorColor04`; editing: source in a code box and the result in a card 20 below (radius 4, 1px border, shadow 0 2 12 black .1) |
| Inline math | rendered in the line; editing: source in mono with a small result bubble .5em below |
| Front matter | same box as a code block; `---` lines above and below while active |
| HTML block, diagrams | show the result; source while active |
| Footnote | fill `$editorColor04`, .8em, opacity .8, label `[^id]:` at the upper left, "↩" at the lower right |
| Image | max 100 %; placeholder = full width x 50, icon + text 14/600 on `$codeBlockBgColor`, radius 2; loading: 400 x 250 with a 22 px spinner; selected: brightness 80 % |
| Search hits | `$highlightColor`, radius 1, one 0.25 s pulse to 120 % |

Code colours, Light (`M/assets/styles/prismjs/light.theme.css`): comment slategray, punctuation `#999`, number / tag `#905`, string `#690`, operator `#9a6e3a`, keyword `#07a`, function `#dd4a68`, variable / regex `#e90`.

---

## 7. Source code mode

`R/components/editorWithTabs/sourceCode.vue` (Ctrl+E). The same frame with the raw text in it: column max 750, margin 50 above and below, centred, transparent background, code font 14 px. Line numbers at the left (option, on), no gutter border. Active line fill `$floatHoverColor`. Lines wrap. Selection `$selectionColor`. Dark themes use a fixed dark code palette (railscasts; One Dark its own), Light the CodeMirror default. The caret position carries over between modes. The search bar of section 8 is not available here; no context menu. Switch is instant.

---

## 8. Search bar in the text

`R/components/search/index.vue`. Ctrl+F, replace Ctrl+R.

- Floats over the text at its top right: top 0, right 20, width **432**, bg `$floatBgColor`, `$floatShadow`, radius 3. Height 37 for search, 74 with replace. Appears without animation.
- Left: a 20 px wide full-height button with a chevron (right = search only, down = with replace); hover `$floatHoverColor`.
- Input 26 high, 14 px, padding 0 8, bg `$inputBgColor`, radius 3; focus: accent border. Inside at the right: "3 / 17" 12 px, then three 24 x 24 toggles (Aa, whole word, .*); on = accent.
- Joined buttons 28 x 28: previous, next. Second row: Replacement input + replace all, replace one. New: close cross at the far right (24 x 28).
- Bad regular expression: red border and a red strip, 28 high, white text, directly under the input.
- Selected text is taken over as the query. Search 150 ms after typing. Enter next, Shift+Enter previous, Tab to the replacement, Ctrl+Alt+Enter replace all, Ctrl+Down back to the text, Esc closes. Buttons without hits: opacity .4.

---

## 9. Messages, dialogs, palette

### 9.1 Message strip in the document (`editorWithTabs/notifications.vue`)
At the **bottom** of the text area, full width, pushes the text up. Padding 8 10, 13 px, solid colour (accent / orange / red), white text. At the right 24 x 24 buttons with a thin white .1 border: OK (if there is a question) and a cross. Used for "file has been changed on disk. Do you want to reload it?", removed files, mixed line endings. One at a time.

### 9.2 Toasts (`R/services/notification`)
Bottom right, 350 wide, radius 5, solid colour, white 14 px text, title 600, shadow 0 8 24 black .18, round icon at the left on white .2. Closes after 10 s, waits while hovered; cross; optional tick button.

### 9.3 Dialog frame
Float bg, radius 8, 1px `$floatBorderColor`, shadow 0 4 8 `$floatBorderColor`, no close cross: Esc or click outside closes. Backdrop: 0.17 `$maskColor` (whitish in light, black .7 in dark); New: black .5 ? (EP). Top offset 15 % of the window ? (EP), fade 0.3 s ? (EP). Questions (save, delete, move) are plain OS message boxes.

### 9.4 Command palette (`R/components/commandPalette`)
Ctrl+Shift+P (commands), Ctrl+P (files). Panel 500 wide, centred near the top, padding 8, 1px border, radius 4. Input 30 high, 14 px, bg `$inputBgColor`. List max 300 high, scroll bar hidden; rows 35 high, padding 0 8, 14 px; at the right shortcut keys as small boxes (12 px, padding 1 7, 1px border, radius 4). Group header 24 high, 12 px, opacity .6. Selected and hovered: `$floatHoverColor`. Details 12 px, opacity .6. Up / Down wrap around, Enter runs, a command can open a second list (themes, encodings, languages). Nothing found: "No matching results". Backdrop as above; fade 0.2 s. Waiting: three 14 px dots swinging ±20 px, 1.2 s.

### 9.5 Others

| Dialog | Width | Content |
|---|---|---|
| About (`about`) | 400 | logo 80 x 80 centred, name (h3), version, copyright, "Made with <3…"; all centred |
| Rename (`rename`) | 410 | only one input, 30 high, 14 px, with a tick button (30 px, hover accent, 0.3 s). Enter confirms |
| Import (`import`) | 450 | dashed box (1px `$sideBarTextColor`, radius 5; drag over: accent + fill) with a 50 x 70 picture, "Import or Open", "Drop here…"; below five 70 x 70 tiles .md .html .docx .tex .wiki. Opens by itself when files are dragged over the window, closes 300 ms after they leave |
| Export settings (`exportSettings`) | 500 | title; tabs Page, Style, Theme, Header & Footer (PDF only), Table of Contents; tab body max 350 high; "Export" primary button at the lower right. Choices are remembered |
| Insert table (`editor.vue`) | 454 | rows 1–30, columns 1–20 side by side, Cancel / OK 70 wide |
| Tweet (0.17 only, `O/components/tweet`) | 450 | accent header 24 px, two faces, text box 80 high, links to GitHub and Twitter. **Removed since** |
| Picture viewer (`mediaViewer`) | full window | black .8 + 5 px blur; cross at (50, 50); toolbar centred at top 50, radius 6: zoom out, %, zoom in, fit, copy (diagrams: save SVG / PNG). + − 0 1, arrows, Esc. Opens with Space on a selected picture ? |

---

## 10. No document open

`R/components/recent/index.vue`. Shown when the last tab closes; the side bar stays. Centre of the editor area: "You have no tabs open." in `$editorColor`, 20 below it a primary button "New File". 0.17: 200 px line illustration in the accent colour instead of the sentence. No list of recent files in either (they are in File ▸ Open Recent and the palette). Before the first paint an empty panel in `$editorBgColor`.

---

## 11. Floating tools of the editor

Frame (`M/ui/baseFloat`): bg `$floatBgColor`, radius **2**, `$floatShadow` (dark themes: 0 4 8 black .2), no border, no arrow; fade 0.2 s; flips and shifts to stay in the window (8 px margin); closes on Esc, a click elsewhere, or 50 px of scrolling. Icons one colour, `$iconColor`; active = accent; hover = `$floatHoverColor`.

| Tool (`M/ui/…`) | Trigger | Place, size, look | Content and actions |
|---|---|---|---|
| **Block handle** `paragraphFrontButton` | pointer over a block or its left margin (checked every 300 ms) | left of the block, 22 gap, level with the first line; 20 x 20, radius 3, icon 14 of the block's type (¶, H1…H6, list, table…), opacity .8 | hover: turns into a six-dot grip with button bg and border, `grab` cursor. Click: block menu. Hold 300 ms and drag: a ghost of the block at .8 follows vertically, a 3 px `$editorColor30` line shows the target; drop moves the block |
| **Block menu** `paragraphFrontMenu` | click on the handle | under the handle; min 230 wide, 14/600, padding 10 0 | top: icon grid "turn into" (cells 40 x 40, icon 18, current type in accent); line; rows 32 high: Duplicate, Copy as ▸ (Markdown, HTML, Rich Text), New Paragraph, Delete (red on hover); shortcuts 13 px at the right. Closes when the pointer leaves. (0.17: rows only, with a "Turn Into ▸" submenu) |
| **Quick insert** `paragraphQuickInsertMenu` | `/` at the start of a paragraph (0.17: `@`) | 10 below the line, left aligned; min 230 wide, max 260 high, no scroll bar | groups with sticky titles (13 px capitals, spacing 1): basic blocks, headings, advanced blocks, (alerts), list blocks, diagrams. Rows 34: icon 16, name 13 px, shortcut 12 px `$editorColor50`. Typing filters (fuzzy, also by syntax). Up / Down / Tab, Enter. "No result". (0.17: rows about 54 high with a bordered 40 px icon tile and a grey example line under the name) |
| **Format bar** `inlineFormatToolbar` | text selected with the mouse or keys, after the mouse is released | 5 above the selection, centred; 265 x 28 | bold, italic, underline, strike, highlight, text colour ▾, inline code, inline math, link, image, thin divider, clear. Icons 16. Active formats in accent. Colour ▾ opens on hover: 236 wide card, 8 text and 16 background swatches 24 x 24, Reset |
| **Link tools** `linkTools` | pointer over a link (option to disable) | 5 below, 100 x 34 | two 28 x 28 buttons, radius 8, divider between: unlink, open. Hides 500 ms after leaving |
| **Image toolbar** `imageToolbar` | click on an image | 10 above, 240 x 30 | edit | inline, left, centre, right | delete; icons 16; current alignment in accent |
| Image handles `imageResizeBar` | same | two bars 10 x 50, radius 5, accent, 2px editor-colour border, on the left and right edge | drag resizes, min 50 wide |
| **Image editor** `imageEditTool` | edit, or click on an empty image | 500 wide, min 190 high, radius 3 | tabs 40 high, "Select" and "Embed link", 3 px accent underline; round inputs 30 high (radius 15): address, in full mode also alt text and title; button 240 wide, radius 8; hint with a "full mode" link. Path completion list 450 wide, rows 28 |
| **Table: insert** `tableChessboard` | from menu / quick insert ? | 153 wide, padding 10 | 6 x 8 grid of 16 px cells, picked area `$selectionColor`; below: two number inputs 30 x 20, "x", accent OK |
| **Table: column bar** `tableColumnToolbar` | pointer up to 27 above a column | above the column, 160 x 24, icons 14 | align left, centre, right, insert left, insert right, divider, delete column (red) |
| **Table: grips** `tableDragBar` | pointer up to 20 below a column or right of a row | pill 24 x 10 (column) or 10 x 24 (row), radius 5, 1px `$editorColor30`, two 4 px dots | click: menu min 160 wide, rows 25, 13 px: insert left / right or above / below, remove. Hold 300 ms and drag: moves the column or row, others glide 0.3 s |
| **Emoji** `emojiSelector` | `:` + letters | 12 below, 348 x max 350 | groups with small capitals titles; cells 36 x 36 round, emoji 24 px. Arrows, Enter |
| **Code language** `codeBlockLanguageSelector` | typing after ``` or in the language field | directly below, 140 x max 156 | rows 28, name 14 px left, language icon right; first is preselected; Enter |
| Preview tools `previewToolBar` | pointer over math, HTML, diagram | inside the block, 5 from its upper right corner, 28 high, radius 7, fill `$editorColor04`, no shadow | (view), edit, delete |
| Footnote `footnoteTool` | click on a footnote mark | 5 below, 300 x 35, radius 5, 12 px | first 100 characters; "Go to" or "Create" in accent |

Right click in the text (`D/main/contextMenu/editor`): native menu: (Spelling ▸) | Insert Paragraph Before, After | Cut, Copy, Paste | Copy As Rich Text, Copy As HTML, Paste as Plain Text.

Stacking, top to bottom: toasts, picture viewer, floats, search bar, block handle, outline, title bar.

---

## 12. Preferences window

Source: `R/pages/preference.vue`, `R/prefComponents/**`, `D/main/windows/setting.ts`.

- A separate window: 950 x 650, min 450 x 350, centred, no frame, only a close button (46 x 32), not minimisable. One instance ?. Changes apply at once; there is no Save.
- **Side bar** 220 wide, `$sideBarBgColor`, top padding 24. "Preferences" 20 px, weight 400, centred. Search: margin 18 above and below, 16 at the sides, 36 high, transparent, magnifier at the left; results drop down as two lines (section 600, setting 12 px); choosing one opens its page and outlines the setting in accent for 1.8 s, fading.
- **Sections**: rows 38 high, 16 px, inset 16, icon 18, gap 12. Hover fill `$sideBarItemHoverBgColor`. Active: `$sideBarTitleColor` and a **4 px bar at the left edge**, outer corners 3, `$highlightThemeColor`, that grows from the middle in 0.25 s.
- **Content**: starts at y = 32, side padding 40, own scroll bar. Page title 18/500; group title 15/500; groups 32 apart. Row: 14 px, 16 above and below, two columns: label (min 32 high) and control (42 %, min 160; switches as wide as they are), gap 24. Under 480 px the control moves below. Note under a label: 12 px italic `$editorColor80`. A small "?" / link icon after a label opens the web page about it.

| Control | Look |
|---|---|
| Switch | outline 2px `$iconColor`, transparent, knob 10 px; on: accent fill; 40 x 20 ? (EP) |
| Select, input | 36 high, transparent, 1px `$editorColor10`, focus 1px accent; list rows 30 high, selected: accent text on accent .1. Text inputs apply after 800 ms or on leaving; wrong value: `$deleteColor` border + message |
| Slider | track 4 px, accent part, knob 12 px; value with unit at the right |
| Theme choice | a card (radius 5, 1px `$editorColor10`) painted in the theme's own colours: "Aa" 24 px bold, a line with a link, a code sample; name below. Click opens a picker dialog (max 800 or 90 %): search, filter All / Light / Dark, grid of such cards (min 150, gap 12); hover and current: 2px accent outline. (0.17: all six cards, 248 x 100, directly on the page) |
| Keyboard shortcuts | groups by menu; rows 52 high with a 1px line: switch, name, at the right the key combination as a pill (hover `$editorColor10`). Click: 160 x 36 field "Press key combination", accent border; Esc cancels. Conflict: toast with links. Fixed footer 65 high with "Restore defaults" |

| Page | Groups |
|---|---|
| General | Language; Opening mode; Window (files / folders in new window); Sidebar and table of contents (position, wrap, opened files, reveal, preview tabs, exclusions, sort) |
| Appearance | Theme (follow system, theme, custom CSS); Window (title bar, scroll bars, smooth scrolling, zoom); Text (sizes, line height, fonts, max width) |
| Editing | Writing preferences; Code block; Spell checker; Miscellaneous (hide insert hint, hide link popup, source line numbers) |
| Files & saving | Auto save (off; delay 5 s); Startup and recovery; File representation (line ending, encoding, trailing newlines) |
| Markdown | Lists; Extensions; Compatibility; Diagrams; Miscellaneous |
| Images & export | Image action (path / folder / upload); Pandoc |
| Keyboard shortcuts | see above |

0.17 sections: General, Editor, Markdown, Theme, Image, Image Uploader.

---

## 13. Motion, in one place

| What | Time |
|---|---|
| Floats, block handle, focus mode | fade 0.2 s ease-in-out |
| Chevrons | 0.25 s ease-out |
| Current-file bar 0.2 s; prefs bar 0.25 s | grow from the middle |
| Tab hover and cross | 0.15 s |
| Title colour active / inactive | 0.4 s |
| Tab reorder | 0.15 s; table cells 0.3 s |
| Jump to heading 0.3 s; typewriter 0.1 s | scroll |
| Outline card | 0.18 s, 8 px |
| Side bar, tab strip, search bar, theme, source mode | **no animation** |

New respects "reduced motion" for the outline, tab reorder and prefs outline.

---

## 14. Not verified (?)

- Element Plus defaults: backdrop colour, dialog position and fade in New, switch size, contents tree font size.
- Exact size of the "☰" glyph; line colours of the 25 themes whose files were read only in part (all values in the 2.2 tables are read from the files).
- Format bar in New: eleven buttons of nominal 35 px sit in 265 px, so they shrink (about 21 each by arithmetic); not seen on screen.
- Ctrl+click on links, Space for the picture viewer, single preferences window, how the table grid opens in New.
- MarkText was not run. Screenshots seen: README (macOS), v0.17.1 docs (interface, settings, quick insert, format bar, block menu, table, image, emoji, focus mode; One Dark), website `themeImages/light.png` (macOS, Classic). No screenshot of the New layout was found; section 1.2 is drawn from the source.
