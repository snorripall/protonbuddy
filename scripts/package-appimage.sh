#!/usr/bin/env bash
set -euo pipefail

root=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)
source "$root/scripts/packaging-version.sh"
version=$(packaging_version "$root")
name="ProtonBuddy-$version-x86_64.AppImage"
output="$root/dist/alpha"
builder="protonbuddy-appimage-builder:$version"
if [[ -n ${APPIMAGE_BUILD_DIR:-} ]]; then
    mkdir -p -- "$APPIMAGE_BUILD_DIR"
    workspace=$(cd -- "$APPIMAGE_BUILD_DIR" && pwd)
else
    workspace=$(mktemp -d "${TMPDIR:-/tmp}/protonbuddy-appimage.XXXXXXXX")
    trap 'rm -rf -- "$workspace"' EXIT
fi

if [[ $(uname -s) != Linux || $(uname -m) != x86_64 ]]; then
    printf 'An x86_64 Linux host is required to build this AppImage.\n' >&2
    exit 1
fi

tools="${APPIMAGE_TOOLS_DIR:-$workspace/tools}"
mkdir -p "$tools" "$workspace/home" "$workspace/cargo" "$workspace/target"
fetch_tool() {
    local file=$1 expected=$2 url=$3
    if [[ ! -f "$tools/$file" ]]; then
        curl --fail --location --retry 2 --output "$tools/$file" "$url"
    fi
    printf '%s  %s\n' "$expected" "$tools/$file" | sha256sum --check --status
}

fetch_tool linuxdeploy.AppImage \
    c20cd71e3a4e3b80c3483cef793cda3f4e990aca14014d23c544ca3ce1270b4d \
    https://github.com/linuxdeploy/linuxdeploy/releases/download/1-alpha-20251107-1/linuxdeploy-x86_64.AppImage
fetch_tool appimagetool.AppImage \
    ed4ce84f0d9caff66f50bcca6ff6f35aae54ce8135408b3fa33abfc3cb384eb0 \
    https://github.com/AppImage/appimagetool/releases/download/1.9.1/appimagetool-x86_64.AppImage
fetch_tool runtime-x86_64 \
    2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d \
    https://github.com/AppImage/type2-runtime/releases/download/20251108/runtime-x86_64
chmod 755 "$tools/linuxdeploy.AppImage" "$tools/appimagetool.AppImage"

docker build --file "$root/scripts/AppImage.Dockerfile" \
    --tag "$builder" "$root/scripts"
revision=$(GIT_MASTER=1 git -C "$root" rev-parse --verify HEAD)
if [[ -n $(GIT_MASTER=1 git -C "$root" status --porcelain) ]]; then
    source_state=dirty
else
    source_state=clean
fi
docker run --rm --user "$(id -u):$(id -g)" \
    --env HOME=/build/home \
    --env CARGO_HOME=/build/cargo \
    --env CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-8}" \
    --env CARGO_TARGET_DIR=/build/target \
    --env SOURCE_REVISION="$revision" \
    --env SOURCE_STATE="$source_state" \
    --mount "type=bind,src=$root,dst=/source,readonly" \
    --mount "type=bind,src=$workspace,dst=/build" \
    --mount "type=bind,src=$tools,dst=/tools,readonly" \
    --workdir /build "$builder" \
    bash /source/scripts/build-appdir.sh

mkdir -p "$output"
mv -- "$workspace/$name" "$output/$name"
(cd "$output" && sha256sum "$name") > "$output/$name.sha256"
printf 'Packaged %s\n' "$output/$name"
