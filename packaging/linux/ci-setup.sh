#!/bin/bash
# What a fresh Ubuntu 24.04 lacks, for GitHub's computers and for a container.
#   ci-setup.sh build    compiling BoltText on it, the tests, and pictures of its window (tools/smoke.py)
#   ci-setup.sh pack     build.sh and check.sh in this folder
set -euo pipefail
root=; [ "$(id -u)" = 0 ] || root=sudo
what=${1-}
case $what in
    build) set -- build-essential pkg-config cmake libfontconfig1-dev libfreetype-dev \
        libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev libxcb1-dev \
        xvfb mesa-vulkan-drivers libvulkan1 libegl1 libgl1-mesa-dri fonts-dejavu-core hunspell-en-us hunspell-ru ;;
    pack) set -- podman crun binutils file squashfs-tools desktop-file-utils appstream rpm curl \
        xvfb x11-utils fuse3 libxcb1 libegl1 libgl1-mesa-dri fonts-dejavu-core ;;
    *) sed -n '2,4p' "$0"; exit 2 ;;
esac

# A mirror that does not answer once cost four minutes: it gets half a minute, and is asked again. Only what comes from the network is
# ended like this, never the installing.
fetch() {
    local try
    for try in 1 2 3 4; do
        $root timeout -k 5 $((try * 40)) apt-get -qq -o Acquire::Retries=2 -o Acquire::http::Timeout=12 -o Acquire::https::Timeout=12 "$@" && return
        echo "apt-get $1: try $try did not work" >&2
        sleep 3
    done
    return 1
}
# Nobody reads manuals here, and writing their index takes longer than the rest.
$root rm -f /var/lib/man-db/auto-update
fetch update
fetch install -y --no-install-recommends --download-only "$@"
$root env DEBIAN_FRONTEND=noninteractive apt-get install -y -qq --no-install-recommends "$@"
if [ "$what" = pack ] && [ -n "${GITHUB_ACTIONS-}" ]; then
    # The images of the distributions: from Google's copy of Docker Hub first, which has no limit for whom it does not know. They are
    # named by their checksum, so it does not matter who gives them.
    $root mkdir -p /etc/containers/registries.conf.d
    printf '[[registry]]\nlocation = "docker.io"\n[[registry.mirror]]\nlocation = "mirror.gcr.io"\n' | $root tee /etc/containers/registries.conf.d/mirror.conf > /dev/null
fi
