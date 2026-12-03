#!/usr/bin/env bash
set -euo pipefail

tag="v$VERSION"
revision=$(git rev-parse HEAD)
native_version=${VERSION//-/\~}

appimage="ProtonBuddy-$VERSION-x86_64.AppImage"
deb="protonbuddy_${native_version}-1_amd64.deb"
rpm="protonbuddy-${native_version}-1.x86_64.rpm"
snap="protonbuddy_${VERSION}_amd64.snap"
(cd dist/alpha && sha256sum --strict -c SHA256SUMS "$appimage.sha256")

# GitHub rewrites tildes in asset names. Stage its actual filenames and checksums
# without changing the packages' local output names or internal versions.
mkdir -p dist/github dist/latest
for asset in "$appimage" "$appimage.sha256" "$deb" "$rpm" "$snap" PKGBUILD protonbuddy-bin.SRCINFO; do
    ln -- "dist/alpha/$asset" "dist/github/${asset//\~/.}"
done
(cd dist/github && sha256sum *.AppImage *.deb *.rpm *.snap PKGBUILD protonbuddy-bin.SRCINFO > SHA256SUMS)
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

tag_ref="refs/tags/$tag"
if git show-ref --verify --quiet "$tag_ref"; then
    if [[ $(git rev-parse "$tag_ref^{commit}") != "$revision" ]]; then
        printf '%s already points to a different source snapshot\n' "$tag" >&2
        exit 1
    fi
else
    git -c user.name='github-actions[bot]' \
        -c user.email=41898282+github-actions[bot]@users.noreply.github.com \
        tag -a "$tag" -m "ProtonBuddy release from $SOURCE_REVISION"
    git -c credential.helper= -c 'credential.helper=!gh auth git-credential' push origin "$tag_ref"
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
    if [[ -f "docs/releases/$VERSION.md" ]]; then
        notes=(--notes-file "docs/releases/$VERSION.md")
    else
        notes=(--notes "Verified Linux x86_64 packages for [source commit \`${SOURCE_REVISION:0:12}\`](https://github.com/$GITHUB_REPOSITORY/commit/$SOURCE_REVISION).")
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
        promote=false  # A late run on an older main commit must not replace Latest.
    fi
elif [[ $latest != *"(HTTP 404)"* ]]; then
    printf '%s\n' "$latest" >&2
    exit 1
fi
gh release edit "$tag" --draft=false --prerelease=false --latest="$promote"
