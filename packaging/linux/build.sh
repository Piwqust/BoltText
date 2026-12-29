#!/bin/bash
# BoltText for Linux as people get it: an AppImage, an archive with install.sh, a .deb and an .rpm, in dist/linux.
#
#   packaging/linux/build.sh                       # for this computer's processor (x86-64 or 64-bit ARM)
#   packaging/linux/build.sh --local               # quicker to build, larger, for a look (the profile "local")
#   packaging/linux/build.sh --no-build            # packs what was compiled last
#   packaging/linux/build.sh --only appimage,deb   # some of them: appimage, tar, deb, rpm
#   packaging/linux/build.sh --out <dir>
#
# It compiles in a container of an old distribution (base.Containerfile, with podman or docker), so that the program starts
# on others as well, and stops if it asks for more than they have (needs.sh). What comes from the network is pinned by
# checksum. Needs: podman or docker, mksquashfs with zstd, desktop-file-validate, appstreamcli, dpkg-deb, rpmbuild:
# packaging/linux/ci-setup.sh pack.
set -euo pipefail

root=$(cd "$(dirname "$0")/../.." && pwd)
pack=$root/packaging/linux
out=$root/dist/linux
build=1 profile=release only=appimage,tar,deb,rpm
while [ $# -gt 0 ]; do
    case $1 in
        --local) profile=local ;;
        --no-build) build= ;;
        --only) only=$2; shift ;;
        --out) out=$2; shift ;;
        -h | --help) sed -n '2,14p' "$0"; exit 0 ;;
        *) echo "build.sh: unknown option $1" >&2; exit 2 ;;
    esac
    shift
done
say() { echo "== $*"; }
stop() { echo "build.sh: $*" >&2; exit 1; }
wants() { [[ ,$only, == *,$1,* ]]; }

# AlmaLinux 8 has this one.
glibc=2.28
id=io.github.piwqust.BoltText

# The AppImage's first part: it mounts the rest and starts it. This one is static and brings its own FUSE, so the
# computer needs no libfuse2. https://github.com/AppImage/type2-runtime/releases/tag/20251108
runtime_tag=20251108
case $(uname -m) in
    x86_64) arch=x86_64 deb_arch=amd64 rpm_arch=x86_64
        runtime=runtime-x86_64 runtime_sum=2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d ;;
    aarch64) arch=arm64 deb_arch=arm64 rpm_arch=aarch64
        runtime=runtime-aarch64 runtime_sum=00cbdfcf917cc6c0ff6d3347d59e0ca1f7f45a6df1a428a0d6d8a78664d87444 ;;
    *) stop "no packages for $(uname -m)" ;;
esac

version=$(sed -n 's/^version *= *"\([^"]*\)".*/\1/p' "$root/Cargo.toml" | head -1)
[[ $version =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || stop "$version is no version"
# The packages carry the time of the last commit, not of the build: the same sources give the same files.
stamp=$(git -C "$root" log -1 --format=%ct 2>/dev/null || stat -c %Y "$root/Cargo.lock")
export SOURCE_DATE_EPOCH=$stamp

# Its own folder beside cargo's: another compiler, other libraries.
target=${CARGO_TARGET_DIR:-$root/target}/linux-packages
stage=$target/stage
mkdir -p "$target" "$out"
out=$(cd "$out" && pwd)

# ---- compile ---------------------------------------------------------------------------------------
if [ -n "$build" ]; then
    options=(--rm --network=host -v "$root:/src:ro" -w /src)
    if command -v podman >/dev/null; then
        # Without the tools for other users' numbers podman works only as root.
        if command -v newuidmap >/dev/null; then
            engine=(podman) options+=(--userns=keep-id)
        else
            engine=(sudo podman)
        fi
        # Stays among the processes of whoever started it, within their limits for memory.
        options+=(--cgroups=disabled --security-opt label=disable)
    elif command -v docker >/dev/null; then
        engine=(docker)
    else
        stop "needs podman or docker"
    fi
    image=bolttext-base:$(sha256sum "$pack/base.Containerfile" | cut -c1-12)
    if ! "${engine[@]}" image inspect "$image" >/dev/null 2>&1; then
        say "the old distribution it is compiled in"
        # What breaks off on its way is no reason to stop.
        for try in 1 2 3; do
            ! "${engine[@]}" build -q -t "$image" -f "$pack/base.Containerfile" "$pack" || break
            [ "$try" != 3 ] || stop "the old distribution could not be made"
            sleep $((try * 10))
        done
    fi
    say "BoltText $version for $arch, $profile"
    registry=${CARGO_HOME:-$HOME/.cargo}/registry
    mkdir -p "$registry"
    "${engine[@]}" run "${options[@]}" --user "$(id -u):$(id -g)" \
        -v "$registry:/cargo/registry" -v "$target:/target" \
        -e HOME=/tmp -e CARGO_HOME=/cargo -e CARGO_TARGET_DIR=/target -e PROFILE="$profile" \
        -e CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-$(nproc)}" -e CARGO_TERM_COLOR="${CARGO_TERM_COLOR:-auto}" -e CARGO_INCREMENTAL=0 \
        "$image" packaging/linux/compile.sh
fi
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
made() { say "$1  $(du -h --apparent-size "$1" | cut -f1)"; }

# ---- what every package holds ----------------------------------------------------------------------------
[ -x "$stage/bolttext" ] || stop "nothing is compiled yet ($stage)"
[ -f "$root/THIRD-PARTY-NOTICES.md" ] || stop "THIRD-PARTY-NOTICES.md is missing: tools/third_party.py writes it"
"$pack/needs.sh" "$glibc" "$stage/bolttext" "$stage"/lib/*
desktop-file-validate "$pack/bolttext.desktop"
day=$(sed -n "s/^## \[${version//./\\.}\] - \([0-9-]*\)$/\1/p" "$root/CHANGELOG.md" | head -1)
sed "s/@VERSION@/$version/; s/@DATE@/${day:-$(date -u -d "@$stamp" +%F)}/" "$pack/metainfo.xml" > "$work/metainfo.xml"
appstreamcli validate --no-net "$work/metainfo.xml"

# tree <folder> <kind> [libraries]: bin, lib and share, as they stand in /usr. The kind of package stands in it, so that
# BoltText can say how to get the next version (crates/update).
tree() {
    local to=$1
    mkdir -p "$to/share/bolttext"
    echo "$2" > "$to/share/bolttext/package"
    install -Dm755 "$stage/bolttext" "$to/bin/bolttext"
    if [ -n "${3-}" ]; then
        install -Dm755 -t "$to/lib/bolttext" "$stage"/lib/*
        install -Dm644 -t "$to/share/doc/bolttext" "$stage"/licenses/*
    fi
    install -Dm644 "$pack/bolttext.desktop" "$to/share/applications/bolttext.desktop"
    install -Dm644 "$pack/bolttext.xml" "$to/share/mime/packages/bolttext.xml"
    install -Dm644 "$work/metainfo.xml" "$to/share/metainfo/$id.metainfo.xml"
    mkdir -p "$to/share/icons"
    cp -r "$stage/icons/hicolor" "$to/share/icons/"
    install -Dm644 -t "$to/share/doc/bolttext" "$root"/{LICENSE,THIRD-PARTY-NOTICES.md}
    chmod -R u=rwX,go=rX "$to"
}

# ---- the AppImage ---------------------------------------------------------------------------------------
if wants appimage; then
    file=$target/$runtime-$runtime_tag
    if ! echo "$runtime_sum  $file" | sha256sum -c --status 2>/dev/null; then
        curl -fsSL --retry 5 --retry-all-errors -o "$file" "https://github.com/AppImage/type2-runtime/releases/download/$runtime_tag/$runtime"
        echo "$runtime_sum  $file" | sha256sum -c --quiet || { rm -f "$file"; stop "the AppImage's runtime is not the one that was looked at"; }
    fi
    dir=$work/AppDir
    tree "$dir/usr" appimage with-libraries
    # No script of ours in between: the program itself is what starts.
    ln -s usr/bin/bolttext "$dir/AppRun"
    # The line belongs to the first part of the file, not to the action at its end.
    sed "s/^StartupWMClass=.*/&\nX-AppImage-Version=$version/" "$pack/bolttext.desktop" > "$dir/bolttext.desktop"
    cp "$stage/icons/hicolor/256x256/apps/bolttext.png" "$dir/bolttext.png"
    ln -s bolttext.png "$dir/.DirIcon"
    # The time comes from SOURCE_DATE_EPOCH.
    mksquashfs "$dir" "$work/image.squashfs" -root-owned -noappend -no-progress -quiet -comp zstd -Xcompression-level 22 -b 1M
    to=$out/bolttext-linux-$arch.AppImage
    cat "$file" "$work/image.squashfs" > "$to.new"
    chmod 755 "$to.new"
    mv "$to.new" "$to"
    made "$to"
fi

# ---- the archive -------------------------------------------------------------------------------------------
if wants tar; then
    dir=$work/tar/bolttext-$version
    tree "$dir" tar with-libraries
    install -m755 "$pack/install.sh" "$dir/install.sh"
    to=$out/bolttext-linux-$arch.tar.gz
    tar -C "$work/tar" --sort=name --mtime="@$stamp" --owner=0 --group=0 --numeric-owner -cf - "bolttext-$version" | gzip -n9 > "$to"
    made "$to"
fi

# ---- for package managers ------------------------------------------------------------------------------------
# These take the three libraries from the distribution, which everyone has. Menus, icons and the kinds of files are brought
# up to date by the distribution itself, so neither runs a script of ours.
if wants deb; then
    dir=$work/deb
    tree "$dir/usr" deb
    mv "$dir/usr/share/doc/bolttext/LICENSE" "$dir/usr/share/doc/bolttext/copyright"
    mkdir "$dir/DEBIAN"
    cat > "$dir/DEBIAN/control" <<C
Package: bolttext
Version: $version
Architecture: $deb_arch
Maintainer: BoltText <noreply@github.com>
Installed-Size: $(du -sk "$dir/usr" | cut -f1)
Depends: libc6 (>= $glibc), libgcc-s1 | libgcc1, libxcb1, libxcb-xkb1, libxkbcommon0, libxkbcommon-x11-0
Recommends: libvulkan1, mesa-vulkan-drivers | vulkan-icd, libegl1, libwayland-client0, xdg-utils, hicolor-icon-theme, shared-mime-info
Suggests: hunspell-dictionary, chromium, pandoc
Section: editors
Priority: optional
Homepage: https://github.com/Piwqust/BoltText
Description: Editor for Markdown and every other text file
 Opens any text file at once, whatever its encoding and size. Markdown is
 edited in its finished look: tables, tasks, formulas and diagrams are drawn
 in place, and the marks appear only where the cursor is.
C
    to=$out/bolttext-linux-$arch.deb
    dpkg-deb --root-owner-group -Zxz -z9 -b "$dir" "$to" >/dev/null
    made "$to"
fi

if wants rpm; then
    dir=$work/rpm
    tree "$dir/files/usr" rpm
    cat > "$work/bolttext.spec" <<C
Name: bolttext
Version: $version
Release: 1
Summary: Editor for Markdown and every other text file
License: MIT
URL: https://github.com/Piwqust/BoltText
Requires: hicolor-icon-theme
Recommends: vulkan-loader, mesa-vulkan-drivers, xdg-utils, shared-mime-info
%description
Opens any text file at once, whatever its encoding and size. Markdown is
edited in its finished look: tables, tasks, formulas and diagrams are drawn
in place, and the marks appear only where the cursor is.
%install
cp -a "$dir/files/." "%{buildroot}/"
%files
/usr/bin/bolttext
/usr/share/bolttext
/usr/share/applications/bolttext.desktop
/usr/share/icons/hicolor/*/apps/bolttext.png
/usr/share/metainfo/$id.metainfo.xml
/usr/share/mime/packages/bolttext.xml
%doc /usr/share/doc/bolttext
C
    rpmbuild -bb --quiet --target "$rpm_arch" --define "_topdir $dir/top" --define "debug_package %{nil}" \
        --define "_build_id_links none" --define "__strip /bin/true" --define "_binary_payload w9.xzdio" \
        --define "_buildhost localhost" --define "use_source_date_epoch_as_buildtime 1" \
        --define "clamp_mtime_to_source_date_epoch 1" "$work/bolttext.spec"
    to=$out/bolttext-linux-$arch.rpm
    mv "$dir/top/RPMS/$rpm_arch/"*.rpm "$to"
    made "$to"
fi
