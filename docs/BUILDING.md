# Building BoltText

BoltText is one program in Rust. There is nothing to download besides its crates, and nothing to run beforehand.

```sh
git clone https://github.com/Piwqust/BoltText
cd BoltText
cargo run --release -p bolttext -- README.md
```

You need Rust 1.93 or later from [rustup.rs](https://rustup.rs). The versions in CI and in the packages are made with 1.100.0. The
first build takes some minutes and a few gigabytes in `target/`.

## What each system needs

**Windows 10 (1809) or later**: the C++ build tools of Visual Studio with a Windows SDK. rustup offers to install them.

**macOS 11 or later**: Apple's command line tools, `xcode-select --install`.

**Linux**: a C and C++ compiler, CMake, and the headers of the libraries for windows and the keyboard.

```sh
# Debian, Ubuntu
sudo apt install build-essential pkg-config cmake libfontconfig1-dev libfreetype-dev \
    libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev libxcb1-dev
# Fedora
sudo dnf install gcc gcc-c++ cmake fontconfig-devel freetype-devel \
    libxkbcommon-devel libxkbcommon-x11-devel wayland-devel libxcb-devel
# Arch
sudo pacman -S --needed base-devel cmake fontconfig freetype2 libxkbcommon libxkbcommon-x11 wayland libxcb
```

To open its window BoltText wants a Vulkan or OpenGL ES driver, which every desktop has. On a computer without a graphics card that
is Mesa: `mesa-vulkan-drivers`.

## The profiles

| | |
| --- | --- |
| `--release` | what people get: smallest and fastest, slow to build |
| `--profile local` | as fast to run, much quicker to build again after a change |
| `--profile setup` | the installer for Windows: as small as it gets |
| none | for the debugger |

## Tests

```sh
cargo fmt --all --check
cargo clippy --all-targets -- -D warnings
cargo test
```

The tests press real keys in a window that is drawn nowhere; none appears. A few want a program that not every computer has, such as a
browser that makes a PDF, and are left out: `cargo test -- --ignored` runs them. `SEEDS=40 cargo test random_keys` presses more keys
at random than usual.

What the tests cannot tell is how it looks. This starts the program as people get it, still without a window on your screen, and takes
pictures of it:

```sh
cargo build --profile local -p bolttext          # on a Mac with --features pictures
python tools/smoke.py target/local/bolttext --out pictures
python tools/wake.py target/local/bolttext.exe      # Windows: the window comes up where it was, on a desktop nobody sees
```

It takes other steps too, `--do steps.txt`. What can stand in such a file is listed at the top of
[drive.rs](../crates/app/src/drive.rs). On Linux it needs `Xvfb`.

## Packages

Each system makes its own. They end up in `dist/`.

| On | Command | Needs besides Rust |
| --- | --- | --- |
| Windows | `powershell -ExecutionPolicy Bypass -File packaging\windows\build.ps1` | nothing |
| macOS | `packaging/macos/build.sh` | Python 3, which comes with the command line tools of Xcode |
| Linux | `packaging/linux/build.sh` | podman or docker, and what `packaging/linux/ci-setup.sh pack` installs on Ubuntu |

The installer for Windows is a program of its own, [crates/setup](../crates/setup/src/lib.rs). It draws its window with the same library as
BoltText, and `bolttext-pack` puts the files of BoltText behind the end of it. `cargo test -p bolttext-setup` goes through every way an
installation can go, on a folder that stands for the computer. The same folder serves for a try by hand:

```sh
bolttext-setup.exe --quiet --root try                                   # installs into try/, with a registry in a file
bolttext-setup.exe --offscreen --shot welcome.png --screen welcome      # a picture of a page, without a window on your screen
bolttext-setup.exe --help
```

`-Local` or `--local` makes them quicker, for a look. The packages for Linux are compiled in a container of AlmaLinux 8, so that they
start on every distribution since 2018. The first time it is put together, which takes a while.

The window of the disk image for the Mac is a photograph of BoltText with a text in it, and lies beside the script that draws it. After a
change of the look make it anew: `python packaging/macos/dmg/draw.py target\local\bolttext.exe`. `make.py` beside it packs the image
and tells Finder where everything stands, without opening Finder.

Beside each of these lies a check that installs or starts what was made, without touching a BoltText you already use:
`packaging\windows\check.ps1`, `packaging/macos/check.sh`, `packaging/linux/check.sh`.

The icons in the packages come from the same pictures as those in the program: `cargo run -p bolttext-icons -- <folder>`. How the
pictures themselves are made: [tools/brand](../tools/brand/README.md).

## Where the systems differ

Nearly all of the code does not know which system it runs on. What differs lies in a few places:

| | |
| --- | --- |
| `crates/app/src/platform/` | one set of functions with a side for Windows, macOS and Linux: settings, files, one program for all files, the clipboard |
| `crates/app/src/frame.rs` | the buttons of the window, and who draws the frame |
| `crates/app/src/menu_bar.rs` | the menus at the top of a Mac's screen |
| `crates/app/src/commands.rs` | the keys, with a list of those that are different on a Mac |
| `crates/app/src/platform/words.rs` | the texts that name something of the system |
| `crates/spell/src/` | the dictionaries |

A file for one system is not compiled on the others. If you change something in `platform/`, the other sides usually want the same
function; CI builds all three.
