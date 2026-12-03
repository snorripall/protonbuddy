#!/usr/bin/env bash

packaging_version() {
    local version
    version=$(awk -F '"' '/^\[package\]$/ { in_package = 1; next }
        /^\[/ { in_package = 0 }
        in_package && /^version = / { print $2; exit }' "$1/src-tauri/Cargo.toml")
    if [[ ! $version =~ ^[0-9]+\.[0-9]+\.[0-9]+(-[a-zA-Z0-9][a-zA-Z0-9.-]*)?$ ]]; then
        printf 'Unsupported ProtonBuddy package version: %s\n' "$version" >&2
        return 1
    fi
    printf '%s\n' "$version"
}
