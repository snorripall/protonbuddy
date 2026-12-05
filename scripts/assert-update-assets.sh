#!/usr/bin/env bash
# Assert GitHub Release assets required by the AppImage updater contract.
# See docs/releases/update-contract.md.
set -euo pipefail

usage() {
    printf 'Usage: %s <version> <asset-dir>\n' "${0##*/}" >&2
    exit 2
}

[[ $# -eq 2 ]] || usage
version=$1
dir=$2

if [[ ! -d $dir ]]; then
    printf 'Asset directory does not exist: %s\n' "$dir" >&2
    exit 1
fi

appimage="ProtonBuddy-${version}-x86_64.AppImage"
required=(
    "$appimage"
    "$appimage.sha256"
    SHA256SUMS
)

missing=0
for name in "${required[@]}"; do
    path="$dir/$name"
    if [[ ! -f $path ]]; then
        printf 'Missing required update asset: %s\n' "$name" >&2
        missing=1
        continue
    fi
    if [[ ! -s $path ]]; then
        printf 'Required update asset is empty: %s\n' "$name" >&2
        missing=1
    fi
done
if ((missing)); then
    exit 1
fi

# Sidecar and aggregate must both verify the versioned AppImage.
(cd -- "$dir" && sha256sum --strict -c "$appimage.sha256")
if ! grep -F -- "$appimage" "$dir/SHA256SUMS" >/dev/null; then
    printf 'SHA256SUMS does not list %s\n' "$appimage" >&2
    exit 1
fi
(cd -- "$dir" && sha256sum --strict -c SHA256SUMS)

printf 'Update contract assets OK for %s in %s\n' "$version" "$dir"
