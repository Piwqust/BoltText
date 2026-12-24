#!/bin/bash
# Compiles Letterpin inside the old base (base.Containerfile) and puts what every package is made of into
# $CARGO_TARGET_DIR/stage: the program, the libraries that not every desktop has, and the icons. Started by build.sh;
# PROFILE says how.
set -euo pipefail
cd "$(dirname "$0")/../.."
profile=${PROFILE:-release}
stage=$CARGO_TARGET_DIR/stage

# The icons come first: they need no flags of ours.
cargo run --locked --release -p letterpin-icons -- "$CARGO_TARGET_DIR/icons"

# The program looks for its libraries beside itself first, and theirs too: DT_RPATH, which DT_RUNPATH would not do.
export RUSTFLAGS="${RUSTFLAGS:-} -C link-arg=-Wl,-rpath,\$ORIGIN/../lib/letterpin -C link-arg=-Wl,--disable-new-dtags"
cargo build --locked --profile "$profile" -p letterpin

rm -rf "$stage"
mkdir -p "$stage/lib" "$stage/licenses"
cp "$CARGO_TARGET_DIR/$profile/letterpin" "$stage/letterpin"
cp -r "$CARGO_TARGET_DIR/icons" "$stage/icons"

# Not on every desktop, so they travel along (all three are MIT). Always ours, never one of ours beside one of the
# computer's: libxkbcommon-x11 hands its insides to libxkbcommon, and two versions of them would not fit together.
for lib in /opt/xkbcommon/lib/libxkbcommon.so.0 /opt/xkbcommon/lib/libxkbcommon-x11.so.0 /usr/lib64/libxcb-xkb.so.1; do
    cp -L "$lib" "$stage/lib/"
    chmod 755 "$stage/lib/${lib##*/}"
    strip --strip-unneeded "$stage/lib/${lib##*/}"
done
cp /opt/xkbcommon/LICENSE "$stage/licenses/LICENSE-libxkbcommon.txt"
# The distribution leaves this one out: https://gitlab.freedesktop.org/xorg/lib/libxcb/-/blob/master/COPYING
cp packaging/linux/LICENSE-libxcb.txt "$stage/licenses/"
