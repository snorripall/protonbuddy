#!/usr/bin/env bash
set -euo pipefail

cp -- "/input/$APPIMAGE_NAME" /build/input.AppImage
printf '%s  /build/input.AppImage\n' "$APPIMAGE_SHA256" | sha256sum --check --strict
chmod 755 /build/input.AppImage
/build/input.AppImage --appimage-extract > /build/extraction.log
mkdir -p /build/prime/meta/gui /build/prime/bin
mv /build/squashfs-root /build/prime/payload
cp /recipe/launcher /build/prime/bin/protonbuddy
chmod 755 /build/prime/bin/protonbuddy
sed "s/@VERSION@/$VERSION/g" /recipe/snap.yaml > /build/prime/meta/snap.yaml
cp /recipe/protonbuddy.desktop /build/prime/meta/gui/
cp /build/prime/payload/protonbuddy.svg /build/prime/meta/gui/
# linuxdeploy already sets the relative ELF search path. Keep it and all
# bundled bytes intact; classic must not inject an LD_LIBRARY_PATH.
readelf --dynamic /build/prime/payload/usr/bin/protonbuddy | tee /build/elf-dynamic.txt
grep -E '\((RUNPATH|RPATH)\).*\$ORIGIN/../lib' /build/elf-dynamic.txt
{
    printf 'Input AppImage: %s\nSHA256: %s\n' "$APPIMAGE_NAME" "$APPIMAGE_SHA256"
    printf 'Packaging: snap pack (local, unasserted); confinement: classic\n'
    printf 'Store approval: uncertain; external classic review required, not obtained.\n'
    cat /build/prime/payload/BUILD-INFO.txt
} > /build/prime/BUILD-INFO.txt
snap pack /build/prime /build --compression=xz
