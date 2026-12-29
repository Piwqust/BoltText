#!/bin/bash
# Builds BoltText.app on a Mac, for Apple silicon and Intel in one, the disk image people download, and the archive a BoltText
# that is installed already fetches for itself (crates/update).
#
#   packaging/macos/build.sh                 # dist/macos/BoltText.app, bolttext-macos-universal.dmg, bolttext-update-macos.tar.xz
#   packaging/macos/build.sh --here          # only for this Mac's processor, and no disk image: for a look
#   packaging/macos/build.sh --local         # quicker to build, larger (the profile "local")
#   packaging/macos/build.sh --no-build      # packs the program that is already built
#   packaging/macos/build.sh --sign <name>   # a certificate of the keychain; without it the app is signed ad hoc
#   packaging/macos/build.sh --out <dir>
#
# With --sign "Developer ID ..." and NOTARY_APPLE_ID, NOTARY_TEAM_ID and NOTARY_PASSWORD set, Apple looks at the disk image
# too (notarytool), and macOS opens the app without a question. See docs/RELEASING.md.
#
# Needs Rust and Apple's command line tools (xcode-select --install).
set -euo pipefail

root=$(cd "$(dirname "$0")/../.." && pwd)
here=$root/packaging/macos
out=$root/dist/macos
profile=release build=1 sign=- universal=1 id=io.github.piwqust.BoltText
while [ $# -gt 0 ]; do
    case $1 in
        --here) universal= ;;
        --local) profile=local ;;
        --no-build) build= ;;
        --sign) sign=$2; shift ;;
        --out) out=$2; shift ;;
        -h | --help) sed -n '2,15p' "$0"; exit 0 ;;
        *) echo "build.sh: what is $1?" >&2; exit 2 ;;
    esac
    shift
done
say() { echo "== $*"; }
stop() { echo "build.sh: $*" >&2; exit 1; }
[ "$(uname)" = Darwin ] || stop "runs on a Mac"
command -v cargo >/dev/null || PATH=$HOME/.cargo/bin:$PATH
command -v cargo >/dev/null || stop "Rust is not installed: https://rustup.rs"
[ -f "$root/THIRD-PARTY-NOTICES.md" ] || stop "THIRD-PARTY-NOTICES.md is missing: tools/third_party.py writes it"

# The same number stands in Info.plist.
export MACOSX_DEPLOYMENT_TARGET=11.0
target=${CARGO_TARGET_DIR:-$root/target}
version=$(sed -n 's/^version *= *"\([^"]*\)".*/\1/p' "$root/Cargo.toml" | head -1)
triples="aarch64-apple-darwin x86_64-apple-darwin"
[ -n "$universal" ] || triples=$(rustc -vV | sed -n 's/^host: //p')

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
cd "$root"

# ---- the program ---------------------------------------------------------------------------------
if [ -n "$build" ]; then
    say "BoltText $version ($profile)"
    # Both processors at once: what one of them waits for the other one has work for.
    set --
    for t in $triples; do
        if command -v rustup >/dev/null; then rustup target add "$t" >/dev/null 2>&1 || true; fi
        set -- "$@" --target "$t"
    done
    cargo build --locked --profile "$profile" "$@" -p bolttext
fi
cargo run --locked --release -p bolttext-icons -- "$work/icons" "$here/Info.plist"
app=$work/image/BoltText.app
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
set --
for t in $triples; do set -- "$@" "$target/$t/$profile/bolttext"; done
lipo -create "$@" -output "$app/Contents/MacOS/bolttext"

# ---- the bundle ----------------------------------------------------------------------------------
# macOS wants numbers: the time of the commit tells two builds of one version apart.
number=$(TZ=UTC git log -1 --date=format-local:%Y%m%d.%H%M --format=%cd 2>/dev/null || date -u +%Y%m%d.%H%M)
sed -e "s/@VERSION@/$version/" -e "s/@BUILD@/$number/" "$here/Info.plist" > "$app/Contents/Info.plist"
plutil -lint -s "$app/Contents/Info.plist"
printf 'APPL????' > "$app/Contents/PkgInfo"
# macOS speaks its own part of the program in the languages it finds folders for.
mkdir "$app/Contents/Resources/en.lproj" "$app/Contents/Resources/ru.lproj"
cp "$here/ru.strings" "$app/Contents/Resources/ru.lproj/InfoPlist.strings"
cp "$work/icons/bolttext.icns" "$work"/icons/files/*.icns "$root/LICENSE" "$root/THIRD-PARTY-NOTICES.md" "$app/Contents/Resources/"
# Newer programs say it as "minos", older ones as the "version" of another part; the linker has a "version" too.
oldest=$(vtool -show-build "$app/Contents/MacOS/bolttext" |
    awk '$1 == "cmd" { old = $2 ~ /VERSION_MIN/ } $1 == "minos" || old && $1 == "version" { print $2 }' | sort -uV | tail -1)
[ "$oldest" = 11.0 ] || stop "the program wants macOS $oldest, and 11.0 was promised"

# ---- the signature -------------------------------------------------------------------------------
# macOS remembers what a person has allowed an app (folders, disks) by the "designated requirement" of its signature. One made
# ad hoc would be the checksum of this very build, and macOS would ask for everything again after each new version; so such a
# build says that it is known by its name.
set -- --force
case $sign in
    -) set -- "$@" -r="designated => identifier \"$id\"" ;;
    "Developer ID"*) set -- "$@" --options runtime --timestamp ;;
esac
say "signing ($([ "$sign" = - ] && echo "ad hoc" || echo "with a certificate"))"
codesign "$@" --sign "$sign" "$app"
codesign --verify --strict --deep "$app"
mkdir -p "$out"
rm -rf "$out/BoltText.app"
ditto "$app" "$out/BoltText.app"
say "$out/BoltText.app: $(lipo -archs "$app/Contents/MacOS/bolttext"), $(du -sh "$out/BoltText.app" | cut -f1)"
[ -n "$universal" ] || exit 0

# ---- for a BoltText that is installed --------------------------------------------------------------
# Not the disk image: that would have to be mounted.
pack=$out/bolttext-update-macos.tar.xz
COPYFILE_DISABLE=1 tar --no-xattrs -C "$work/image" -cJf "$pack" BoltText.app
mkdir "$work/look"
tar -C "$work/look" -xf "$pack"
codesign --verify --strict --deep "$work/look/BoltText.app"
say "$pack  $(du -h "$pack" | cut -f1)"

# ---- the disk image ------------------------------------------------------------------------------
# A window that is drawn, and an icon for the volume (dmg/make.py). Its two helpers come with their checksums, into a folder that goes away.
image=$out/bolttext-macos-universal.dmg
python3 -m venv "$work/tools"
for try in 1 2 3; do
    ! "$work/tools/bin/pip" install -q --disable-pip-version-check --require-hashes --no-deps -r "$here/dmg/requirements.txt" || break
    [ "$try" != 3 ] || stop "what the disk image needs could not be fetched"
    sleep $((try * 10))
done
"$work/tools/bin/python" "$here/dmg/make.py" "$app" "$image"
hdiutil verify -quiet "$image"
if [ "$sign" != - ]; then codesign --force --timestamp --sign "$sign" "$image" || stop "the disk image could not be signed"; fi
if [ -n "${NOTARY_PASSWORD-}" ]; then
    say "Apple looks at it"
    xcrun notarytool submit "$image" --wait --apple-id "$NOTARY_APPLE_ID" --team-id "$NOTARY_TEAM_ID" --password "$NOTARY_PASSWORD"
    xcrun stapler staple "$image"
fi
say "$image  $(du -h "$image" | cut -f1)"
