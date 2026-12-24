#!/bin/bash
# Inside a container of check.sh: starts one package and says whether its window came.
#   check-inside.sh appimage|unpacked|tar|package <where the picture and the words go>
# The packages lie in /p, or in $PACKAGES where it runs without a container.
set -euo pipefail
kind=$1 to=$2 p=${PACKAGES:-/p}
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
fail() { echo "   FAIL  $kind: $*"; [ ! -s "$to.txt" ] || tail -8 "$to.txt" | sed 's/^/         /'; exit 1; }
: > "$to.txt"
# Whatever runs here could change what people will download, if it were let.
if [ -z "${PACKAGES-}" ]; then
    mount -o remount,rw,bind "$p" 2>/dev/null || true
    for f in "$p"/letterpin-linux-*; do
        if (: >> "$f") 2>/dev/null; then fail "the packages can be written to in here"; fi
    done
    if (: > "$p/new") 2>/dev/null; then fail "files can be put beside the packages in here"; fi
fi
export HOME=$work/home XDG_RUNTIME_DIR=$work/run LANG=C.UTF-8
unset XDG_DATA_HOME XDG_CONFIG_HOME XDG_CACHE_HOME APPIMAGE APPDIR
mkdir -p "$HOME" "$XDG_RUNTIME_DIR"; chmod 700 "$XDG_RUNTIME_DIR"
case $kind in
    appimage | unpacked)
        app=$work/Letterpin.AppImage
        cp "$p"/*.AppImage "$app"; chmod 755 "$app"
        [ "$kind" = appimage ] || export APPIMAGE_EXTRACT_AND_RUN=1 ;;
    tar)
        tar -C "$work" -xzf "$p"/letterpin-linux-*.tar.gz
        "$work"/letterpin-*/install.sh > "$to.txt"
        app=$HOME/.local/bin/letterpin
        desktop-file-validate "$HOME/.local/share/applications/letterpin.desktop"
        grep -q "text/markdown:\*\.mdown" "$HOME/.local/share/mime/globs" || fail "it brings no kinds of files" ;;
    package)
        app=$(command -v letterpin) || fail "it is not there"
        grep -q "letterpin.desktop" /usr/share/applications/mimeinfo.cache || fail "it opens no files" ;;
esac
"$app" --version > "$to.txt" 2>&1 || fail "it does not start"
grep -qE '^Letterpin [0-9]+\.[0-9]+\.[0-9]+$' "$to.txt" || fail "it says something else"

# The frame of the screen lies in a file.
mkdir -p "$work/frame"
display=60
while [ -e "/tmp/.X$display-lock" ]; do display=$((display + 1)); done
Xvfb ":$display" -screen 0 1280x860x24 -fbdir "$work/frame" > /dev/null 2>&1 &
screen=$!
export DISPLAY=:$display
for _ in $(seq 100); do ! xwininfo -root >/dev/null 2>&1 || break; sleep 0.1; done
unset WAYLAND_DISPLAY
{ echo "# Letterpin"; for n in $(seq 40); do echo; echo "Line $n of a **text** with a [link](a.md) and \`code\`."; done; } > "$work/text.md"
"$app" --data "$work/data" "$work/text.md" > "$to.txt" 2>&1 &
pid=$!
came= drawn=
for _ in $(seq 240); do
    kill -0 $pid 2>/dev/null || break
    if xwininfo -root -tree 2>/dev/null | grep -q '"letterpin"'; then
        came=1
        # A black window packs into 8 KB, one with a text into much more.
        size=$(gzip -c "$work/frame/Xvfb_screen0" | wc -c)
        if [ "$size" -gt 20000 ]; then drawn=1; break; fi
    fi
    sleep 0.25
done
sleep 1
cp "$work/frame/Xvfb_screen0" "$to.xwd"
alive=; kill -0 $pid 2>/dev/null && alive=1
# The second one hands its file over and leaves.
second=
if [ -n "$alive" ]; then
    echo "second" > "$work/second.txt"
    if timeout 20 "$app" --data "$work/data" "$work/second.txt" >> "$to.txt" 2>&1; then second=1; fi
    "$app" --data "$work/data" --quit >> "$to.txt" 2>&1 || true
    for _ in $(seq 40); do kill -0 $pid 2>/dev/null || break; sleep 0.25; done
fi
ended=1
if kill -9 $pid 2>/dev/null; then ended=; fi
wait $pid 2>/dev/null || true
kill $screen 2>/dev/null || true
[ -n "$came" ] || fail "no window came"
[ -n "$drawn" ] || fail "the window stayed black"
[ -n "$alive" ] || fail "it ended by itself"
[ -n "$second" ] || fail "a second start does not hand its file over"
[ -n "$ended" ] || fail "it does not end when it is asked to"
grep -q "second.txt" "$work/data/session.json" || fail "the file of the second start was not opened"
echo "   ok    $kind"
if [ "$kind" = tar ]; then
    "$work"/letterpin-*/install.sh --remove >> "$to.txt"
    left=$(find "$HOME/.local" -name '*letterpin*' | head -3)
    [ -z "$left" ] || fail "install.sh --remove leaves $left"
    echo "   ok    install.sh takes it away again"
fi
