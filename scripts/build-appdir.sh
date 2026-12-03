#!/usr/bin/env bash
set -euo pipefail

source /source/scripts/packaging-version.sh
version=$(packaging_version /source)
cd /source/src-tauri
cargo build --locked --release --bin protonbuddy

mkdir -p /build/appimage-tmp
export TMPDIR=/build/appimage-tmp
rm -rf -- /build/ProtonBuddy.AppDir
/tools/linuxdeploy.AppImage --appimage-extract-and-run \
    --appdir /build/ProtonBuddy.AppDir \
    --executable /build/target/release/protonbuddy \
    --desktop-file /source/scripts/assets/protonbuddy.desktop \
    --icon-file /source/scripts/assets/protonbuddy.svg

{
    printf 'Version: %s\n' "$version"
    printf 'Source revision: %s\n' "$SOURCE_REVISION"
    printf 'Source state: %s\n' "$SOURCE_STATE"
    printf 'Build baseline: Ubuntu 22.04 x86_64, GLIBC 2.35\n'
    printf 'Rust compiler: %s\n' "$(rustc --version)"
    printf '\nDirect ELF dependencies before bundling:\n'
    ldd /build/target/release/protonbuddy
} > /build/ProtonBuddy.AppDir/BUILD-INFO.txt

ARCH=x86_64 /tools/appimagetool.AppImage --appimage-extract-and-run \
    --runtime-file /tools/runtime-x86_64 \
    /build/ProtonBuddy.AppDir "/build/ProtonBuddy-$version-x86_64.AppImage"
