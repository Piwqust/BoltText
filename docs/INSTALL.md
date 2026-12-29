# Installing BoltText

All files are on [the latest release](https://github.com/Piwqust/BoltText/releases/latest). Your settings and drafts stay when a newer
version comes.

- [New versions](#new-versions)
- [Windows](#windows)
- [macOS](#macos)
- [Linux](#linux)
- [Is the file the right one?](#is-the-file-the-right-one)

## New versions

Twice a day BoltText asks GitHub whether there is a newer version, and fetches it. Then **Update** stands in the line at the bottom of the
window. Press it: the new version takes the place of the old one, and your texts stay open, saved or not. Nothing happens before you press.
**Check for updates** in the list of commands (`F1`) asks at once.

| How you got BoltText | What the button does |
| --- | --- |
| the installer for Windows, the app in **Applications** on a Mac, the AppImage in a folder of your own | updates it |
| the zip, a `.deb`, an `.rpm`, the `.tar.gz` | opens the page with the new files |

Versions up to 0.5 do not have the button: install this one over them once.

That is all BoltText goes online for. It says there which program and which version it is, and nothing else. **Settings → Look for new
versions** switches it off. What it fetches is signed, and a file with another signature is not started.

## Windows

Windows 10, version 1809, or later.

**Installer.** Run `bolttext-setup.exe` and press **Install**. It installs for you alone and needs no administrator. Before that you can
choose:

- whether Markdown, notes and logs open in BoltText,
- whether code, data and settings do too,
- whether `bolttext` is a command in the terminal. A terminal that is open already learns of it only when you open a new one,
- whether there is a shortcut on the desktop.

**By hand** a newer version is the same file again: run it and press **Update**. BoltText may stay open. To change one of the choices later, or to repair something: Windows Settings → Apps → BoltText → Modify.

**In a script** `bolttext-setup.exe --quiet` does all that without a window, and `--help` lists the rest.

**Zip.** Unpack `bolttext-windows-x64.zip` anywhere and start `bolttext.exe`. Nothing is installed. Settings still go into
`%APPDATA%\BoltText`; to keep them elsewhere, start it with `bolttext --data <folder>`.

**The first start.** Windows may show a blue window, "Windows protected your PC", because the program carries no paid signature. Press
**More info**, then **Run anyway**. It asks once.

**If files still open in another program**, you have once chosen that program by hand, and Windows lets only you change it: right-click a
file, **Open with**, **Choose another app**, BoltText, **Always**. Or go to **Settings → Files that open in BoltText → Open the list**
in BoltText itself.

**Removing it.** Windows Settings → Apps → BoltText → Uninstall. Every kind of file goes back to the program that opened it before.
Settings and drafts stay in `%APPDATA%\BoltText`, because there may be unsaved texts among them. With a tick they go into the recycle bin
as well.

BoltText was called Folio before. If you still have Folio, the installer removes it first, and BoltText takes over its settings, tabs
and unsaved texts when it starts for the first time.

## macOS

macOS 11 or later, on Apple silicon and on Intel.

Open `bolttext-macos-universal.dmg` and drag BoltText into Applications: the window that opens says so too. After that the disk can be
ejected and the file thrown away.

**The first start.** macOS says that it cannot check the program for malicious software, because it carries no paid signature. Close that
message, open **System Settings → Privacy & Security**, scroll down and press **Open Anyway** beside BoltText. Up to macOS 14 it is enough
to right-click BoltText and choose **Open**. It asks once.

**As the program for your files.** BoltText → Settings → **Files that open in BoltText**. For one kind of file only: select such a file in
the Finder, press `⌘I`, choose BoltText under **Open with** and press **Change All**.

**In a terminal.** One command makes `bolttext notes.md` work:

```sh
sudo mkdir -p /usr/local/bin
sudo ln -sf /Applications/BoltText.app/Contents/MacOS/bolttext /usr/local/bin/bolttext
```

**Removing it.** Quit BoltText and move it to the Trash. Settings and drafts stay in `~/Library/Application Support/BoltText`. If you had
switched on "Get ready at login", switch it off first, or delete `~/Library/LaunchAgents/io.github.piwqust.BoltText.plist`.

## Linux

x86-64 and 64-bit ARM (`arm64` in the names of the files), on Wayland and X11, on distributions since 2018: Ubuntu 20.04, Debian 10,
Fedora 29, RHEL 8 and everything newer.

| | |
| --- | --- |
| Debian, Ubuntu, Mint | `sudo apt install ./bolttext-linux-x86_64.deb` |
| Fedora, RHEL, openSUSE | `sudo dnf install ./bolttext-linux-x86_64.rpm`, or `sudo zypper install --allow-unsigned-rpm ./bolttext-linux-x86_64.rpm` |
| Any, without installing | `chmod +x bolttext-linux-x86_64.AppImage`, then start it |
| Any, for you alone | unpack `bolttext-linux-x86_64.tar.gz` and run `./install.sh` in it |

`install.sh` puts it into `~/.local`, with an entry in the menu; `install.sh --remove` takes it away. If `bolttext` is not found in a
terminal afterwards, `~/.local/bin` is not on your `PATH`.

**As the program for your files.** Settings → **Files that open in BoltText**. The button is there once BoltText is installed: a desktop
does not know an AppImage that was only downloaded.

**Spelling** uses the Hunspell dictionaries of your system. If the settings show none, install them: `hunspell-en-us`, `hunspell-ru` and
so on.

**Removing it.** With your package manager, or `./install.sh --remove`. Settings and drafts stay in `~/.config/bolttext`.

If no window opens, start `bolttext` in a terminal: it says what is missing. Mostly that is a graphics driver, `mesa-vulkan-drivers`.

What Linux does not allow a program: on Wayland it cannot keep its window above the others by itself. Most desktops offer that in the menu
of the window, with a right click on its title.

## On every system

**PDF and printing** go through a browser. For PDF that is Chrome, Edge, Chromium, Brave or Vivaldi; it runs unseen, and your text
does not leave the computer. **Word, OpenDocument, EPUB and LaTeX** need [Pandoc](https://pandoc.org/installing.html).

**After its last window is closed** BoltText stays in memory, so that the next file opens at once. `bolttext --quit` ends it, and
**Settings → Keep ready after closing** switches that off.

## Is the file the right one?

`SHA256SUMS.txt` on the page of the release has the checksums:

```sh
sha256sum --ignore-missing -c SHA256SUMS.txt      # Linux
shasum -a 256 --ignore-missing -c SHA256SUMS.txt  # macOS
Get-FileHash bolttext-setup.exe                  # Windows, PowerShell
```

GitHub also keeps a signed note of which files were made by this repository, and from which commit:

```sh
gh attestation verify bolttext-setup.exe --repo Piwqust/BoltText
```
