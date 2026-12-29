#!/bin/bash
# Starts the BoltText.app out of the disk image people get and tells whether it opens a file and ends.
#
#   packaging/macos/check.sh <bolttext-macos-universal.dmg> <folder for what it said>
#
# It runs from a copy, with a home folder of its own, and shows no window. For both processors, if this Mac can run both.
set -euo pipefail
image=$1 out=$2
mkdir -p "$out"
work=$(mktemp -d)
mnt=
trap '[ -z "$mnt" ] || hdiutil detach -quiet -force "$mnt" || true; rm -rf "$work"' EXIT
stop() { echo "check.sh: $*" >&2; exit 1; }

hdiutil verify -quiet "$image" || stop "the disk image is damaged"
mkdir "$work/mnt"
hdiutil attach -quiet -readonly -nobrowse -noautoopen -mountpoint "$work/mnt" "$image" && mnt=$work/mnt
ditto "$mnt/BoltText.app" "$work/BoltText.app"
[ "$(readlink "$mnt/Applications")" = /Applications ] || stop "there is no way to the Applications folder in it"
# Its window is drawn: how Finder shows it, the picture and the icon of the volume. dmg/make.py has looked whether Finder finds the picture.
for part in .DS_Store ._background.tiff .VolumeIcon.icns; do [ -s "$mnt/$part" ] || stop "its window has no $part"; done
[ "$(sips -g pixelWidth "$mnt/._background.tiff" | awk '/pixelWidth/ { print $2 }')" -gt 0 ] || stop "the picture of its window cannot be read"
[[ $(xattr -px com.apple.FinderInfo "$mnt" | tr -d ' \n') == ????????????????04* ]] || stop "the volume does not show its own icon"
hdiutil detach -quiet "$mnt" && mnt=
app=$work/BoltText.app
exe=$app/Contents/MacOS/bolttext
codesign --verify --strict --deep "$app" || stop "the signature does not fit"
[ "$(plutil -extract LSMinimumSystemVersion raw -o - "$app/Contents/Info.plist")" = 11.0 ] || stop "another macOS than 11 is asked for"
[ -s "$app/Contents/Resources/bolttext.icns" ] || stop "it has no icon"
kinds=0
while icon=$(plutil -extract "CFBundleDocumentTypes.$kinds.CFBundleTypeIconFile" raw -o - "$app/Contents/Info.plist" 2>/dev/null); do
    sips -g pixelWidth "$app/Contents/Resources/$icon.icns" >/dev/null || stop "files have no icon $icon"
    kinds=$((kinds + 1))
done
[ $kinds -gt 20 ] || stop "only $kinds kinds of files have an icon"
archs=" $(lipo -archs "$exe") "
[[ $archs == *" arm64 "* && $archs == *" x86_64 "* ]] || stop "it is not for both processors:$archs"

for a in arm64 x86_64; do
    if ! arch "-$a" /usr/bin/true 2>/dev/null; then echo "[$a] this Mac cannot run it"; continue; fi
    mkdir -p "$work/$a"
    echo "# A text" > "$work/$a/text.md"
    printf 'wait 500\nkey ctrl-end\ntype more\nwait 300\n' > "$work/$a/steps.txt"
    HOME=$work/$a CFFIXED_USER_HOME=$work/$a arch "-$a" "$exe" --version | tee "$out/$a.txt"
    grep -q '^BoltText ' "$out/$a.txt" || stop "[$a] it does not start"
    HOME=$work/$a CFFIXED_USER_HOME=$work/$a arch "-$a" "$exe" --offscreen --data "$work/$a/data" --do "$work/$a/steps.txt" \
        "$work/$a/text.md" >> "$out/$a.txt" 2>&1 &
    pid=$!
    for _ in $(seq 240); do kill -0 $pid 2>/dev/null || break; sleep 0.25; done
    if kill -0 $pid 2>/dev/null; then
        sample $pid 1 -file "$out/$a-sample.txt" >/dev/null 2>&1 || true
        kill -9 $pid
        stop "[$a] it does not end; see $a-sample.txt"
    fi
    wait $pid || { cat "$out/$a.txt" >&2; stop "[$a] it failed"; }
    grep -q text.md "$work/$a/data/session.json" || stop "[$a] it did not open the file"
    echo "[$a] it opens a file and ends"
done
