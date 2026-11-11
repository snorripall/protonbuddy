#!/usr/bin/env bash
set -euo pipefail

source "$(dirname -- "${BASH_SOURCE[0]}")/packaging-native/common.sh"
native_stage rpm protonbuddy-0.1.0~alpha.1-1.x86_64.rpm
native_container fedora:44 build-rpm.sh
native_publish
