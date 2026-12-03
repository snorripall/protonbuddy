#!/usr/bin/env bash
set -euo pipefail

source "$(dirname -- "${BASH_SOURCE[0]}")/packaging-native/common.sh"
native_stage deb "protonbuddy_${native_version}-1_amd64.deb"
native_container ubuntu:22.04 build-deb.sh
native_publish
