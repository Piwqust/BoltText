#!/bin/bash
# What a fresh Ubuntu 24.04 lacks, for GitHub's computers and for a container.
#   ci-setup.sh build    compiling Letterpin on it, the tests, and pictures of its window (tools/smoke.py)
#   ci-setup.sh pack     build.sh and check.sh in this folder
set -euo pipefail
root=; [ "$(id -u)" = 0 ] || root=sudo
case ${1-} in
    build) set -- build-essential pkg-config cmake libfontconfig1-dev libfreetype-dev \
        libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev libxcb1-dev \
        xvfb mesa-vulkan-drivers libvulkan1 libegl1 libgl1-mesa-dri fonts-dejavu-core hunspell-en-us hunspell-ru ;;
    pack) set -- podman crun binutils file squashfs-tools desktop-file-utils appstream rpm curl \
        xvfb x11-utils fuse3 libxcb1 libegl1 libgl1-mesa-dri fonts-dejavu-core ;;
    *) sed -n '2,4p' "$0"; exit 2 ;;
esac
$root apt-get update -qq
$root env DEBIAN_FRONTEND=noninteractive apt-get install -y -qq --no-install-recommends "$@"
