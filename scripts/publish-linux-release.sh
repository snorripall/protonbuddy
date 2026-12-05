#!/usr/bin/env bash
set -euo pipefail

# Keep checksum sidecars and SHA256SUMS on every Release. The AppImage updater
# selects the versioned AppImage + digest (see docs/releases/update-contract.md).
# Do not replace that full-file path with zsync/signing-only metadata.
root=$(cd "$(dirname "$0")/.." && pwd)
tag="v$VERSION"
revision=$(git rev-parse HEAD)
native_version=${VERSION//-/\~}

appimage="ProtonBuddy-$VERSION-x86_64.AppImage"
deb="protonbuddy_${native_version}-1_amd64.deb"
rpm="protonbuddy-${native_version}-1.x86_64.rpm"
snap="protonbuddy_${VERSION}_amd64.snap"
bash "$root/scripts/assert-update-assets.sh" "$VERSION" dist/alpha

# GitHub rewrites tildes in asset names. Stage its actual filenames and checksums
# without changing the packages' local output names or internal versions.
mkdir -p dist/github dist/latest
for asset in "$appimage" "$appimage.sha256" "$deb" "$rpm" "$snap" PKGBUILD protonbuddy-bin.SRCINFO; do
    ln -- "dist/alpha/$asset" "dist/github/${asset//\~/.}"
done
(cd dist/github && sha256sum *.AppImage *.deb *.rpm *.snap PKGBUILD protonbuddy-bin.SRCINFO > SHA256SUMS)
bash "$root/scripts/assert-update-assets.sh" "$VERSION" dist/github
assets=(
    "dist/github/$appimage" "dist/github/$appimage.sha256"
    "dist/github/${deb//\~/.}" "dist/github/${rpm//\~/.}" "dist/github/$snap"
    dist/github/{PKGBUILD,protonbuddy-bin.SRCINFO,SHA256SUMS}
)
for pair in "$appimage:ProtonBuddy-x86_64.AppImage" \
    "$deb:protonbuddy-amd64.deb" "$rpm:protonbuddy-x86_64.rpm" "$snap:protonbuddy-amd64.snap"; do
    stable=${pair#*:}
    cp -- "dist/alpha/${pair%:*}" "dist/latest/$stable"
    (cd dist/latest && sha256sum -- "$stable" > "$stable.sha256")
    assets+=("dist/latest/$stable" "dist/latest/$stable.sha256")
done

# Stable Latest AppImage is for humans/website only; still require its sidecar.
if [[ ! -s dist/latest/ProtonBuddy-x86_64.AppImage.sha256 ]]; then
    printf 'Missing stable AppImage checksum sidecar\n' >&2
    exit 1
fi

# Tags are created manually; the Action only publishes for an existing tag.
tag_ref="refs/tags/$tag"
if ! git show-ref --verify --quiet "$tag_ref"; then
    printf 'Missing release tag %s; create and push it manually before publishing\n' "$tag" >&2
    exit 1
fi
if [[ $(git rev-parse "$tag_ref^{commit}") != "$revision" ]]; then
    printf '%s points to a different commit than the packaged source snapshot\n' "$tag" >&2
    exit 1
fi

if release=$(gh release view "$tag" --json isDraft,assets,isPrerelease 2>&1); then
    if [[ $(jq -r '.isDraft' <<< "$release") == false ]]; then
        if [[ $(jq -r '.isPrerelease' <<< "$release") != false ]]; then
            printf 'Existing release %s is a prerelease; refusing to replace published assets\n' "$tag" >&2
            exit 1
        fi
        for asset in "${assets[@]}"; do
            if ! jq -e --arg name "${asset##*/}" 'any(.assets[]; .name == $name and .state == "uploaded")' \
                <<< "$release" > /dev/null; then
                printf 'Existing release %s is missing %s\n' "$tag" "${asset##*/}" >&2
                exit 1
            fi
        done
        printf '%s is already published\n' "$tag"
        exit 0
    fi
elif [[ $release == "release not found" ]]; then
    # Prefer GitHub-generated notes covering every commit since the previous tag.
    notes=(--generate-notes)
    previous_tag=$(git describe --tags --abbrev=0 --match 'v*' "$tag^" 2>/dev/null || true)
    if [[ -n "$previous_tag" ]]; then
        notes+=(--notes-start-tag "$previous_tag")
    fi
    # Optional curated notes are prepended to the generated changelog.
    if [[ -f "docs/releases/$VERSION.md" ]]; then
        notes+=(--notes-file "docs/releases/$VERSION.md")
    fi
    gh release create "$tag" --draft --verify-tag --title "Proton Buddy $VERSION" "${notes[@]}"
else
    printf '%s\n' "$release" >&2
    exit 1
fi

# An interrupted upload leaves only a draft; the previous download URLs stay live.
gh release upload "$tag" --clobber "${assets[@]}"
promote=true
if latest=$(gh api "repos/$GITHUB_REPOSITORY/releases/latest" --jq .tag_name 2>&1); then
    latest_revision=$(git rev-parse --verify "refs/tags/$latest^{commit}")
    if [[ $SOURCE_REVISION != "$latest_revision" ]] &&
        git merge-base --is-ancestor "$SOURCE_REVISION" "$latest_revision"; then
        promote=false  # A late run on an older tag must not replace Latest.
    fi
elif [[ $latest != *"(HTTP 404)"* ]]; then
    printf '%s\n' "$latest" >&2
    exit 1
fi
gh release edit "$tag" --draft=false --prerelease=false --latest="$promote"
