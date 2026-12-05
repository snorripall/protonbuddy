#!/usr/bin/env bash
# Shared staging of the verified AppImage payload, never its outer runtime.
set -euo pipefail

root=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/../.." && pwd)
source "$root/scripts/packaging-version.sh"
version=$(packaging_version "$root")
native_version=${version//-/\~}

native_stage() {
    format=$1
    package_name=$2
    appimage_name="ProtonBuddy-$version-x86_64.AppImage"
    appimage=$(realpath -e -- "${APPIMAGE_PATH:-$root/dist/alpha/$appimage_name}")
    output=${NATIVE_OUTPUT_DIR:-$root/dist/alpha}

    [[ $(uname -s) == Linux && $(uname -m) == x86_64 ]] || {
        printf 'Native packaging requires an x86_64 Linux host.\n' >&2
        return 1
    }
    [[ $(basename -- "$appimage") == "$appimage_name" ]]
    # Only accept the adjacent sidecar naming this artifact, not other paths.
    read -r digest checksum_name < "$appimage.sha256"
    [[ $digest =~ ^[[:xdigit:]]{64}$ && $checksum_name == "$appimage_name" ]]
    [[ $(wc -l < "$appimage.sha256") -eq 1 ]]
    (cd -- "$(dirname -- "$appimage")" && sha256sum -c --strict "$appimage_name.sha256")

    mkdir -p -- "$output"
    output=$(cd -- "$output" && pwd)
    for destination in "$output/$package_name" "$output/$package_name.sha256"; do
        if [[ -e $destination || -L $destination ]]; then
            printf 'Refusing to overwrite %s\n' "$destination" >&2
            return 1
        fi
    done
    # RUN_TMP is a parent directory; only our unique child is ever removed.
    workspace=$(mktemp -d "${RUN_TMP:-${TMPDIR:-/tmp}}/protonbuddy-$format.XXXXXXXX")
    container="protonbuddy-$format-$(basename -- "$workspace")"
    trap 'native_cleanup' EXIT
    trap 'exit 130' INT
    trap 'exit 143' TERM
    mkdir -p "$workspace/tmp" "$workspace/cache" "$workspace/out"
    export TMPDIR="$workspace/tmp" XDG_CACHE_HOME="$workspace/cache"
    (cd -- "$workspace" && "$appimage" --appimage-extract)

    appdir="$workspace/squashfs-root"
    stage="$workspace/stage"
    install -d "$stage/usr/bin" "$stage/usr/lib/protonbuddy/bin" \
        "$stage/usr/lib/protonbuddy/lib" "$stage/usr/share/applications" \
        "$stage/usr/share/icons/hicolor/scalable/apps" "$stage/usr/share/doc/protonbuddy"
    for size in 16 24 32 48 64 128 256 512; do
        install -d "$stage/usr/share/icons/hicolor/${size}x${size}/apps"
    done
    install -m 755 "$appdir/usr/bin/protonbuddy" "$stage/usr/lib/protonbuddy/bin/protonbuddy"
    cp -a -- "$appdir/usr/lib/." "$stage/usr/lib/protonbuddy/lib/"
    # Keep GLIBC and the Vulkan loader/driver on the host, even on future rebuilds.
    for library in "$stage"/usr/lib/protonbuddy/lib/*; do
        case $(basename -- "$library") in
            libc.so*|libm.so*|libpthread.so*|libdl.so*|librt.so*|ld-linux*|libvulkan*)
                printf 'Unexpected host library in payload: %s\n' "$library" >&2
                return 1 ;;
        esac
    done
    for elf in "$stage/usr/lib/protonbuddy/bin/protonbuddy" "$stage"/usr/lib/protonbuddy/lib/*; do
        readelf -h "$elf" | grep -q 'Machine:.*Advanced Micro Devices X86-64'
        highest=$(readelf --version-info "$elf" | grep -o 'GLIBC_[0-9][0-9.]*' | sort -Vu | tail -n 1)
        if [[ $(printf '%s\n' GLIBC_2.35 "$highest" | sort -V | tail -n 1) != GLIBC_2.35 ]]; then
            printf 'Payload exceeds GLIBC 2.35 baseline: %s (%s)\n' "$elf" "$highest" >&2
            return 1
        fi
    done
    install -m 755 "$root/scripts/packaging-native/protonbuddy" "$stage/usr/bin/protonbuddy"
    install -m 644 "$root/scripts/assets/protonbuddy.desktop" "$stage/usr/share/applications/"
    install -m 644 "$root/scripts/assets/protonbuddy.svg" "$stage/usr/share/icons/hicolor/scalable/apps/"
    for size in 16 24 32 48 64 128 256 512; do
        install -m 644 \
            "$root/scripts/assets/icons/hicolor/${size}x${size}/apps/protonbuddy.png" \
            "$stage/usr/share/icons/hicolor/${size}x${size}/apps/"
    done
    install -m 644 "$appdir/BUILD-INFO.txt" "$stage/usr/share/doc/protonbuddy/"
    install -m 644 "$root/scripts/packaging-native/package-notes.txt" "$stage/usr/share/doc/protonbuddy/"
    printf '%s  %s\n' "$digest" "$appimage_name" > "$stage/usr/share/doc/protonbuddy/SOURCE-AppImage.sha256"
}

native_container() {
    docker run --rm --name "$container" --platform linux/amd64 \
        --env HOST_UID="$(id -u)" --env HOST_GID="$(id -g)" \
        --env PACKAGE_NAME="$package_name" --env NATIVE_VERSION="$native_version" \
        --mount "type=bind,src=$workspace/stage,dst=/stage,readonly" \
        --mount "type=bind,src=$workspace/out,dst=/out" \
        --mount "type=bind,src=$root/scripts/packaging-native,dst=/packaging,readonly" \
        "$1" bash "/packaging/$2"
}

native_publish() {
    (cd -- "$workspace/out" && sha256sum "$package_name" > "$package_name.sha256")
    # The temporary parent can be on another filesystem; link within output.
    publish_dir=$(mktemp -d "$output/.protonbuddy-$format.XXXXXXXX")
    cp -- "$workspace/out/$package_name" "$workspace/out/$package_name.sha256" "$publish_dir/"
    # Hard links publish atomically without replacing a pre-existing user file.
    ln -- "$publish_dir/$package_name" "$output/$package_name"
    ln -- "$publish_dir/$package_name.sha256" "$output/$package_name.sha256"
    printf 'Packaged %s\n' "$output/$package_name"
}

native_cleanup() {
    status=$?
    trap - EXIT
    docker rm -f "$container" >/dev/null 2>&1 || true
    if [[ -n ${publish_dir:-} ]]; then
        rm -rf -- "$publish_dir"
    fi
    rm -rf -- "$workspace"
    exit "$status"
}
