---
name: release
description: >-
  Cut a ProtonBuddy Linux release by bumping the Cargo version, committing,
  creating an annotated vX.Y.Z tag, and pushing that tag so the tag-only
  GitHub Actions release workflow runs. Use when the user invokes /release
  or explicitly asks to ship, cut, or publish a release.
disable-model-invocation: true
---

# ProtonBuddy `/release`

Manual, on-demand release. Do **not** release on ordinary pushes or PR merges.
Only a pushed `v*` tag starts `.github/workflows/release-linux.yml`.

## When to use

- User typed `/release` (or asked you to cut/ship/publish a ProtonBuddy release).
- The tree is ready to ship (intended commits are on the branch you will tag).

Do **not** use this skill for routine commits, CI debugging, or draft packaging experiments.

## Preconditions

1. Confirm you are on the intended release branch (normally `main`, up to date with `origin/main`).
2. `git status` must be clean except for the version bump you are about to make. If unrelated dirty files exist, stop and ask.
3. Fetch tags: `git fetch origin --tags`.
4. Read the current version from `src-tauri/Cargo.toml` (`[package].version`) and the latest `v*` tag (`git tag -l 'v*' --sort=-v:refname | head -1`).
5. Confirm the tag-only workflow exists at `.github/workflows/release-linux.yml` (triggers on `push.tags: ["v*"]` only).

## Choose the next version

Ask the user which bump they want unless they already said so:

| Bump | Rule | Example |
|------|------|---------|
| **patch** | `X.Y.(Z+1)` | `0.1.0` → `0.1.1` |
| **minor** | `X.(Y+1).0` | `0.1.3` → `0.2.0` |
| **major** | `(X+1).0.0` | `0.2.0` → `1.0.0` |
| **exact** | User supplies `X.Y.Z` or `X.Y.Z-alpha.N` | `0.2.0-alpha.1` |

- Default suggestion when the user is unsure: **patch**.
- The Git tag must be `v` + the Cargo version (e.g. Cargo `0.1.2` → tag `v0.1.2`).
- Refuse to proceed if `v$VERSION` already exists locally or on `origin`.

## Bump Cargo.toml and Cargo.lock

1. Set `version = "..."` under `[package]` in `src-tauri/Cargo.toml` to the chosen version.
2. Update the matching `protonbuddy` package entry in `src-tauri/Cargo.lock` (the `[[package]]` block with `name = "protonbuddy"`) to the same version. Prefer editing that entry directly or regenerating via Cargo in `src-tauri/` if you already use Cargo for other release checks—do not leave Cargo.toml and Cargo.lock disagreeing.
3. Do **not** change unrelated dependency versions.

## Commit

If the version files differ from HEAD:

```bash
git add src-tauri/Cargo.toml src-tauri/Cargo.lock
git commit -m "Release ProtonBuddy <VERSION>"
```

- Commit only the version bump files unless the user explicitly included other release-ready changes.
- Do **not** add `Co-authored-by: Cursor` (or attribute the commit to Cursor).
- If the version is already correct on HEAD and matches the intended release, skip the commit.

Optional: if `docs/releases/<VERSION>.md` exists or the user asks for curated notes, leave that file in the tree before tagging. GitHub release notes still auto-generate from commits since the previous tag; a notes file is prepended by the publish script when present.

## Tag and push (this is what triggers CI)

Verify Cargo version `V` and planned tag `v$V` match, then:

```bash
# Sanity: package version must equal tag without the leading v
python3 - <<'PY'
import tomllib, pathlib, sys
v = tomllib.loads(pathlib.Path("src-tauri/Cargo.toml").read_text())["package"]["version"]
print(v)
PY

git tag -a "v$V" -m "Proton Buddy $V"
git push origin HEAD
git push origin "v$V"
```

Rules:

- Use an **annotated** tag (`git tag -a`), never a lightweight tag.
- Push the commit first (if you created one), then push **only that tag**. Pushing the tag is what starts the Linux release workflow.
- Do **not** push other tags. Do **not** rely on pushing `main` alone to release.
- After push, confirm: `git rev-parse "v$V^{commit}"` equals the release commit, and Cargo.toml on that commit still reads `version = "$V"`.

## After the tag is pushed

1. Point the user at the Actions run for “Linux release” on tag `v$V`.
2. When the workflow finishes, the GitHub Release for `v$V` should include packages plus notes generated from commits since the previous `v*` tag.
3. Report: version, tag, commit SHA, Actions URL, and (when available) the Release URL.

## Failure / abort cases

Stop and ask the user if:

- The bump type is unclear.
- The working tree has unrelated changes.
- `v$V` already exists.
- Cargo.toml and Cargo.lock versions would disagree.
- You are not on the intended branch / HEAD is not what should ship.
- Tag push was rejected (protect the tag; do not force-push tags unless the user explicitly requests it).
