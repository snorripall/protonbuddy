#!/usr/bin/env bash
set -euo pipefail

source "$(dirname -- "${BASH_SOURCE[0]}")/packaging-native/common.sh"
native_stage rpm "protonbuddy-${native_version}-1.x86_64.rpm"
native_container fedora:44 build-rpm.sh
native_publish
