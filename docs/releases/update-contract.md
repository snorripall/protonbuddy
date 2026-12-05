# GitHub Releases update contract

This document locks the artifact contract between Linux release CI and the
in-app updater (AppImage self-update MVP). Change it only with an intentional
release-pipeline change.

## Version and tag

| Field | Rule |
| --- | --- |
| Source of truth | `app/Cargo.toml` `[package].version` |
| Git tag | `v{version}` (example: Cargo `0.1.2` → tag `v0.1.2`) |
| Enforcement | `scripts/prepare-linux-release.py` refuses a mismatched tag |
| Prereleases | GitHub `releases/latest` returns the latest **non-prerelease**. Alpha tags published as prerelease are out of the MVP check path |

## Assets every Linux release must publish

All names below are for **x86_64**. Paths are GitHub Release asset basenames.

### Updater-selected (machine)

The in-app updater **must** prefer these versioned assets on the release that
matches the discovered tag. It must **not** follow the unversioned “Latest”
names for apply, so a late publish of an older tag cannot race the download.

| Asset | Role |
| --- | --- |
| `ProtonBuddy-<semver>-x86_64.AppImage` | Primary download for AppImage self-update |
| `ProtonBuddy-<semver>-x86_64.AppImage.sha256` | Preferred SHA-256 sidecar (one `sha256sum` line naming the AppImage basename) |
| `SHA256SUMS` | Aggregate checksum file for the release; fallback if the per-asset sidecar is missing |

`<semver>` is the Cargo version string (for example `0.1.2` or `0.2.0-alpha.1`).
GitHub may rewrite `~` in Debian/RPM asset names; the AppImage pattern above
does not use tildes.

Digest resolution order for the updater:

1. Read `ProtonBuddy-<semver>-x86_64.AppImage.sha256` from the **same** release.
2. Else find the AppImage basename line inside that release’s `SHA256SUMS`.
3. Refuse to apply if neither yields a matching digest.

### Human / website (stable “Latest” names)

These remain for manual download and the website. The updater must ignore them
when applying an update.

| Asset | Role |
| --- | --- |
| `ProtonBuddy-x86_64.AppImage` | Stable AppImage name |
| `ProtonBuddy-x86_64.AppImage.sha256` | Checksum for the stable AppImage |
| `protonbuddy-amd64.deb` / `.rpm` / `.snap` (+ `.sha256`) | Stable package names (notify-only for in-app updates) |

### Other formats (publish; not self-applied)

Versioned `.deb`, `.rpm`, `.snap`, AUR `PKGBUILD` / `.SRCINFO`, and their
checksums stay in the release for package-managed installs. MVP in-app apply
is AppImage-only; other channels are notify-only.

## CI guarantees

- `.github/workflows/release-linux.yml` builds packages, verifies the versioned
  AppImage checksum, regenerates `SHA256SUMS`, and uploads the versioned
  AppImage, `*.AppImage.sha256`, and `SHA256SUMS` as artifacts.
- `scripts/publish-linux-release.sh` re-checks those digests, uploads every
  required asset (including stable Latest copies), and fails if an updater
  asset is missing before a published release is accepted.
- `scripts/assert-update-assets.sh` is the shared name/presence check used by
  the workflow and the publish script.

## Integrity path (MVP)

Full-file download over HTTPS + SHA-256 against the release sidecar /
`SHA256SUMS` is the supported apply path. Do **not** remove checksum sidecars
or make zsync/delta the only way to update.

## Optional later (phase 2 / 3)

These may be **added** later without replacing the MVP contract:

- `.zsync` / AppImageUpdate-style delta metadata next to the versioned AppImage
- Minisign / GPG / embedded AppImage signatures for publisher authenticity
- CI assert that updater asset names exist on every published Release (already
  enforced at publish time; may grow into a post-upload API check)

None of those additions may drop `ProtonBuddy-<semver>-x86_64.AppImage`, its
`.sha256` sidecar, or `SHA256SUMS`.
