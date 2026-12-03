#!/usr/bin/env python3
"""Validate a tagged release source snapshot for Linux packaging CI."""

import os
import re
import subprocess
import sys
import tomllib
from pathlib import Path

MANIFEST = Path("src-tauri/Cargo.toml")


def git(*args, **kwargs):
    return subprocess.check_output(["git", *args], text=True, **kwargs).strip()


def plan(base):
    """Releases run only from manually pushed v* tags that match Cargo.toml."""
    if os.environ.get("GITHUB_REF_TYPE") != "tag":
        sys.exit("Linux releases run only from pushed version tags (for example v0.1.2).")
    tag = os.environ["GITHUB_REF_NAME"]
    if tag != f"v{base}":
        sys.exit(f"The release tag must match the Cargo version (v{base}), got {tag}.")
    return base


def prepare(base, version):
    # Manual tagging: bump Cargo.toml on the release commit before creating v*.
    if base != version:
        sys.exit(
            f"Packaged version {version} must match Cargo.toml ({base}). "
            "Bump the crate version, commit, then tag that commit."
        )
    if git("status", "--porcelain"):
        sys.exit("A clean source checkout is required to package a release.")


if __name__ == "__main__":
    base = tomllib.loads(MANIFEST.read_text())["package"]["version"]
    if len(sys.argv) == 1:
        print(plan(base))
    else:
        version = sys.argv[1]
        if not re.fullmatch(r"[0-9]+\.[0-9]+\.[0-9]+(?:-[A-Za-z0-9][A-Za-z0-9.-]*)?", version):
            sys.exit(f"Invalid release version: {version}")
        prepare(base, version)
