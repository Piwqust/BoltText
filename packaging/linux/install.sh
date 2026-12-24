#!/bin/sh
# Puts Letterpin from this folder on the computer, or takes it away again.
#
#   ./install.sh                     for you alone, into ~/.local: no administrator needed
#   sudo ./install.sh --system       for everybody, into /usr/local
#   ./install.sh --remove            takes it away (with --system: that one). Settings and drafts stay
#
# Run over an older version it replaces that one. Letterpin also runs without being installed: bin/letterpin in this folder.
set -eu

here=$(cd "$(dirname "$0")" && pwd)
prefix=$HOME/.local
share=${XDG_DATA_HOME:-$HOME/.local/share}
remove=
for a; do
    case $a in
        --system) prefix=/usr/local share=/usr/local/share ;;
        --remove) remove=1 ;;
        -h | --help) sed -n '2,8p' "$0" | cut -c3-; exit 0 ;;
        *) echo "install.sh: unknown option $a" >&2; exit 2 ;;
    esac
done
[ -f "$here/share/applications/letterpin.desktop" ] || { echo "install.sh belongs into the unpacked folder of Letterpin" >&2; exit 1; }

# The one that waits in memory for the next file would go on being the old one.
if [ -x "$prefix/bin/letterpin" ]; then "$prefix/bin/letterpin" --quit >/dev/null 2>&1 || true; fi

# Every file of this archive, and where it goes.
each() {
    (cd "$here" && find bin lib share -type f) | while IFS= read -r f; do
        case $f in share/*) to=$share/${f#share/} ;; *) to=$prefix/$f ;; esac
        "$1" "$here/$f" "$to"
    done
}
put() {
    mkdir -p "$(dirname "$2")"
    # A new file in place of the old one: a Letterpin that still runs keeps its own.
    cp "$1" "$2.new"
    mv -f "$2.new" "$2"
}
take() { rm -f "$2"; }

if [ -n "$remove" ]; then
    each take
    rmdir "$prefix/lib/letterpin" "$share/doc/letterpin" 2>/dev/null || true
    echo "Letterpin is removed. Your settings and drafts are still in ${XDG_CONFIG_HOME:-$HOME/.config}/letterpin."
else
    each put
    # A menu does not always look into ~/.local/bin.
    sed "s|^Exec=letterpin|Exec=\"$prefix/bin/letterpin\"|" "$here/share/applications/letterpin.desktop" \
        > "$share/applications/letterpin.desktop"
    echo "Letterpin is installed. It is in the menu of your desktop; in a terminal: $prefix/bin/letterpin"
fi

# The menu, the kinds of files and the icons are looked up in lists that have to be made again.
update-desktop-database -q "$share/applications" 2>/dev/null || true
update-mime-database "$share/mime" 2>/dev/null || true
gtk-update-icon-cache -qtf "$share/icons/hicolor" 2>/dev/null || true
