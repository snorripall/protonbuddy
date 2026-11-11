#!/usr/bin/env bash
set -euo pipefail

root=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)
if [[ $(uname -s) != Linux || $(uname -m) != x86_64 ]]; then
    printf 'An x86_64 Linux host with Docker is required.\n' >&2
    exit 1
fi
if (( $# > 1 )); then
    printf 'Usage: %s [ProtonBuddy-VERSION-x86_64.AppImage]\n' "$0" >&2
    exit 1
fi
if (( $# == 1 )); then
    input=$(realpath -- "$1")
else
    shopt -s nullglob
    inputs=("$root"/dist/alpha/ProtonBuddy-*-x86_64.AppImage)
    if (( ${#inputs[@]} != 1 )); then
        printf 'Specify exactly one AppImage when dist/alpha has zero or multiple versions.\n' >&2
        exit 1
    fi
    input=${inputs[0]}
fi
name=$(basename -- "$input")
if [[ ! $name =~ ^ProtonBuddy-([a-zA-Z0-9][a-zA-Z0-9.+~-]*)-x86_64\.AppImage$ ]]; then
    printf 'Expected ProtonBuddy-VERSION-x86_64.AppImage.\n' >&2
    exit 1
fi
version=${BASH_REMATCH[1]}
# Only accept the matching basename, never paths from an unchecked checksum file.
mapfile -t checksums < "$input.sha256"
if (( ${#checksums[@]} != 1 )); then
    printf 'The AppImage sidecar must contain exactly one checksum.\n' >&2
    exit 1
fi
read -r digest recorded extra <<< "${checksums[0]}"
if [[ ! $digest =~ ^[a-fA-F0-9]{64}$ || ${recorded#\*} != "$name" || -n $extra ]]; then
    printf 'The checksum sidecar must name the matching AppImage basename.\n' >&2
    exit 1
fi
(cd -- "$(dirname -- "$input")" && sha256sum --check --strict "$name.sha256")

workspace=$(mktemp -d "${TMPDIR:-/tmp}/protonbuddy-snap.XXXXXXXX")
builder="protonbuddy-snap-builder:$(basename -- "$workspace" | tr '[:upper:]' '[:lower:]')"
container="protonbuddy-snap-$(basename -- "$workspace" | tr '[:upper:]' '[:lower:]')"
cleanup() {
    docker rm --force "$container" >/dev/null 2>&1 || true
    docker image rm "$builder" >/dev/null 2>&1 || true
    rm -rf -- "$workspace"
}
trap cleanup EXIT
output="$root/dist/alpha"
mkdir -p -- "$output"
docker build --file "$root/packaging/snap/Dockerfile" --tag "$builder" "$root/packaging/snap"
docker run --rm --name "$container" --user "$(id -u):$(id -g)" \
    --env VERSION="$version" --env APPIMAGE_NAME="$name" --env APPIMAGE_SHA256="$digest" \
    --mount "type=bind,src=$(dirname -- "$input"),dst=/input,readonly" \
    --mount "type=bind,src=$root/packaging/snap,dst=/recipe,readonly" \
    --mount "type=bind,src=$workspace,dst=/build" \
    --workdir /build "$builder" bash /recipe/build.sh
artifact="protonbuddy_${version}_amd64.snap"
mv -- "$workspace/$artifact" "$output/$artifact"
printf 'Packaged %s\n' "$output/$artifact"
