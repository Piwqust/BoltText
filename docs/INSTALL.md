# Installing Letterpin

All files are on [the latest release](https://github.com/Piwqust/Letterpin/releases/latest). Letterpin never goes online, so it does
not look for new versions either. To update, install the new one over the old one. Your settings and drafts stay.

- [Windows](#windows)
- [macOS](#macos)
- [Linux](#linux)
- [Is the file the right one?](#is-the-file-the-right-one)

## Windows

Windows 10, version 1809, or later.

**Installer.** Run `letterpin-setup.exe`. It installs for you alone and needs no administrator. It asks three things:

- whether Markdown, notes and logs open in Letterpin,
- whether settings, data and source code do too,
- whether `letterpin` is a command in the terminal. A terminal that is open already learns of it only when you open a new one.

**Zip.** Unpack `letterpin-windows-x64.zip` anywhere and start `letterpin.exe`. Nothing is installed. Settings still go into
`%APPDATA%\Letterpin`; to keep them elsewhere, start it with `letterpin --data <folder>`.

**The first start.** Windows may show a blue window, "Windows protected your PC", because the program carries no paid signature. Press
**More info**, then **Run anyway**. It asks once.

**If files still open in another program**, you have once chosen that program by hand, and Windows lets only you change it: right-click a
file, **Open with**, **Choose another app**, Letterpin, **Always**. Or go to **Settings → Files that open in Letterpin → Open the list**
in Letterpin itself.

**Removing it.** Windows Settings → Apps → Letterpin → Uninstall. Every kind of file goes back to the program that opened it before.
Settings and drafts stay in `%APPDATA%\Letterpin`, because there may be unsaved texts among them. Delete that folder if you do not need
it.

Letterpin was called Folio before. If you still have Folio, the installer removes it first, and Letterpin takes over its settings, tabs
and unsaved texts when it starts for the first time.

## macOS

macOS 11 or later, on Apple silicon and on Intel.

Open `letterpin-macos-universal.dmg` and drag Letterpin into Applications.

**The first start.** macOS says that it cannot check the program for malicious software, because it carries no paid signature. Close that
message, open **System Settings → Privacy & Security**, scroll down and press **Open Anyway** beside Letterpin. Up to macOS 14 it is enough
to right-click Letterpin and choose **Open**. It asks once.

**As the program for your files.** Letterpin → Settings → **Files that open in Letterpin**. For one kind of file only: select such a file in
the Finder, press `⌘I`, choose Letterpin under **Open with** and press **Change All**.

**In a terminal.** One command makes `letterpin notes.md` work:

```sh
sudo mkdir -p /usr/local/bin
sudo ln -sf /Applications/Letterpin.app/Contents/MacOS/letterpin /usr/local/bin/letterpin
```

**Removing it.** Quit Letterpin and move it to the Trash. Settings and drafts stay in `~/Library/Application Support/Letterpin`. If you had
switched on "Get ready at login", switch it off first, or delete `~/Library/LaunchAgents/io.github.piwqust.Letterpin.plist`.

## Linux

x86-64 and 64-bit ARM (`arm64` in the names of the files), on Wayland and X11, on distributions since 2018: Ubuntu 20.04, Debian 10,
Fedora 29, RHEL 8 and everything newer.

| | |
| --- | --- |
| Debian, Ubuntu, Mint | `sudo apt install ./letterpin-linux-x86_64.deb` |
| Fedora, RHEL, openSUSE | `sudo dnf install ./letterpin-linux-x86_64.rpm`, or `sudo zypper install --allow-unsigned-rpm ./letterpin-linux-x86_64.rpm` |
| Any, without installing | `chmod +x letterpin-linux-x86_64.AppImage`, then start it |
| Any, for you alone | unpack `letterpin-linux-x86_64.tar.gz` and run `./install.sh` in it |

`install.sh` puts it into `~/.local`, with an entry in the menu; `install.sh --remove` takes it away. If `letterpin` is not found in a
terminal afterwards, `~/.local/bin` is not on your `PATH`.

**As the program for your files.** Settings → **Files that open in Letterpin**. The button is there once Letterpin is installed: a desktop
does not know an AppImage that was only downloaded.

**Spelling** uses the Hunspell dictionaries of your system. If the settings show none, install them: `hunspell-en-us`, `hunspell-ru` and
so on.

**Removing it.** With your package manager, or `./install.sh --remove`. Settings and drafts stay in `~/.config/letterpin`.

If no window opens, start `letterpin` in a terminal: it says what is missing. Mostly that is a graphics driver, `mesa-vulkan-drivers`.

What Linux does not allow a program: on Wayland it cannot keep its window above the others by itself. Most desktops offer that in the menu
of the window, with a right click on its title.

## On every system

**PDF and printing** go through a browser. For PDF that is Chrome, Edge, Chromium, Brave or Vivaldi; it runs unseen, and your text
does not leave the computer. **Word, OpenDocument, EPUB and LaTeX** need [Pandoc](https://pandoc.org/installing.html).

**After its last window is closed** Letterpin stays in memory, so that the next file opens at once. `letterpin --quit` ends it, and
**Settings → Keep ready after closing** switches that off.

## Is the file the right one?

`SHA256SUMS.txt` on the page of the release has the checksums:

```sh
sha256sum --ignore-missing -c SHA256SUMS.txt      # Linux
shasum -a 256 --ignore-missing -c SHA256SUMS.txt  # macOS
Get-FileHash letterpin-setup.exe                  # Windows, PowerShell
```

GitHub also keeps a signed note of which files were made by this repository, and from which commit:

```sh
gh attestation verify letterpin-setup.exe --repo Piwqust/Letterpin
```
