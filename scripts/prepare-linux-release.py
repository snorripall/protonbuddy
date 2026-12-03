#!/usr/bin/env python3
"""Select a release version and check out its reproducible source snapshot in CI."""

import os
import re
import subprocess
import sys
import tomllib
from pathlib import Path

MANIFEST = Path("src-tauri/Cargo.toml")
LOCKFILE = Path("src-tauri/Cargo.lock")


def git(*args, **kwargs):
    return subprocess.check_output(["git", *args], text=True, **kwargs).strip()


def plan(base):
    if os.environ["GITHUB_REF_TYPE"] == "tag":
        if os.environ["GITHUB_REF_NAME"] != f"v{base}":
            sys.exit(f"The release tag must match the Cargo version (v{base}).")
        return base

    source = git("rev-parse", "HEAD")
    tags = set()
    for line in git(
        "for-each-ref", "--format=%(refname:strip=2)%09%(contents:subject)", "refs/tags/v*"
    ).splitlines():
        tag, _, subject = line.partition("\t")
        if subject == f"ProtonBuddy release from {source}":
            return tag[1:]  # Resume a run that already pushed its tag.
        tags.add(tag)
    if f"v{base}" in tags and git("rev-parse", f"refs/tags/v{base}^{{commit}}") == source:
        return base

    series = re.fullmatch(r"(\d+\.\d+\.(?:\d+-alpha\.)?)(\d+)", base)
    if not series:
        sys.exit(f"Automatic releases require an alpha.N or stable Cargo version, got {base}.")
    prefix, minimum = series.groups()
    pattern = re.compile(rf"v{re.escape(prefix)}(\d+)")
    used = [int(match[1]) for tag in tags if (match := pattern.fullmatch(tag))]
    return f"{prefix}{max(int(minimum), max(used, default=-1) + 1)}"


def update_version(path, pattern, version):
    text = path.read_text()
    amended, count = re.subn(pattern, lambda match: match[1] + version, text)
    if count != 1:
        sys.exit(f"Expected one ProtonBuddy version entry in {path}, found {count}.")
    path.write_text(amended)


def prepare(base, version):
    if base == version:
        return
    # Keep main untouched while making the tag and binary use the same Cargo version.
    update_version(MANIFEST, r'(?m)(^\[package\]\n(?:(?!\[)[^\n]*\n)*?version = ")[^"\n]+', version)
    update_version(LOCKFILE, r'(?m)(^\[\[package\]\]\nname = "protonbuddy"\nversion = ")[^"\n]+', version)
    git("add", "--", str(MANIFEST), str(LOCKFILE))
    date = git("show", "-s", "--format=%cI", "HEAD")
    identity = {
        f"GIT_{role}_{field}": value
        for role in ("AUTHOR", "COMMITTER")
        for field, value in {
            "NAME": "github-actions[bot]",
            "EMAIL": "41898282+github-actions[bot]@users.noreply.github.com",
            "DATE": date,
        }.items()
    }
    revision = git(
        "-c", "commit.gpgSign=false", "commit-tree", git("write-tree"),
        "-p", "HEAD", "-m", f"Release ProtonBuddy {version}", env=os.environ | identity,
    )
    git("checkout", "--detach", revision)


if __name__ == "__main__":
    base = tomllib.loads(MANIFEST.read_text())["package"]["version"]
    if len(sys.argv) == 1:
        print(plan(base))
    else:
        version = sys.argv[1]
        if not re.fullmatch(r"[0-9]+\.[0-9]+\.[0-9]+(?:-[A-Za-z0-9][A-Za-z0-9.-]*)?", version):
            sys.exit(f"Invalid release version: {version}")
        if git("status", "--porcelain"):
            sys.exit("A clean source checkout is required to package a release.")
        prepare(base, version)
