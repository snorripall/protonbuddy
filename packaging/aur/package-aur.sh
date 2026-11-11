#!/usr/bin/env bash
set -euo pipefail
export LC_ALL=C
umask 022

if [[ $# != 1 || ! $1 =~ ^[0-9]+\.[0-9]+\.[0-9]+(-[[:alnum:]][[:alnum:].-]*)?$ ]]; then
    printf 'Usage: bash packaging/aur/package-aur.sh VERSION (without the v prefix)\n' >&2
    exit 1
fi

version=$1
directory=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)
root=$(cd -- "$directory/../.." && pwd)
output="$root/dist/alpha"
name="ProtonBuddy-${version}-x86_64.AppImage"
image="$output/$name"
if [[ ! -f $image || ! -f $image.sha256 ]]; then
    printf 'Build %s and its .sha256 sidecar first.\n' "$name" >&2
    exit 1
fi

mapfile -t checksum_lines < "$image.sha256"
if [[ ${#checksum_lines[@]} != 1 ]]; then
    printf 'Expected one checksum in %s.sha256.\n' "$name" >&2
    exit 1
fi
read -r expected recorded extra <<< "${checksum_lines[0]}"
if [[ ! $expected =~ ^[[:xdigit:]]{64}$ || $recorded != "$name" || -n $extra ]]; then
    printf 'Expected a SHA256 sidecar naming exactly %s.\n' "$name" >&2
    exit 1
fi
actual=$(sha256sum -- "$image")
actual=${actual%% *}
if [[ $actual != "${expected,,}" ]]; then
    printf 'AppImage checksum does not match its sidecar.\n' >&2
    exit 1
fi

staging=$(mktemp -d "$output/.aur.XXXXXXXX")
trap 'rm -rf -- "$staging"' EXIT
template=$(< "$directory/PKGBUILD.in")
template=${template//@PKGVER@/${version//-/_}}
template=${template//@VERSION@/$version}
template=${template//@SHA256@/$actual}
printf '%s\n' "$template" > "$staging/PKGBUILD"

# Emit the fields used by this single-package recipe in makepkg's order.
# Sourcing our generated recipe keeps the CI generator independent of makepkg.
(
    source "$staging/PKGBUILD"
    printf 'pkgbase = %s\n' "$pkgname"
    for field in pkgdesc pkgver pkgrel url arch license depends optdepends \
        provides conflicts noextract options source sha256sums; do
        declare -n values="$field"
        for value in "${values[@]}"; do
            printf '\t%s = %s\n' "$field" "$value"
        done
    done
    printf '\npkgname = %s\n' "$pkgname"
) > "$staging/protonbuddy-bin.SRCINFO"

mv -- "$staging/PKGBUILD" "$output/PKGBUILD"
mv -- "$staging/protonbuddy-bin.SRCINFO" "$output/protonbuddy-bin.SRCINFO"
printf 'Generated dist/alpha/PKGBUILD and dist/alpha/protonbuddy-bin.SRCINFO\n'
