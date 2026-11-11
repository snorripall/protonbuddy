#!/usr/bin/env bash
set -euo pipefail

cd -- "$(dirname -- "${BASH_SOURCE[0]}")/src-tauri"

# Keep GPU acceleration without the NVIDIA/Wayland presentation freeze.
# Set PROTONBUDDY_USE_WAYLAND=1 to explicitly use native Wayland instead.
if [[ -d /sys/module/nvidia && -n "${WAYLAND_DISPLAY:-}" && -n "${DISPLAY:-}" \
    && "${PROTONBUDDY_USE_WAYLAND:-0}" != 1 ]]; then
    unset WAYLAND_DISPLAY
fi

# Leave Vulkan driver overrides untouched; software rendering is opt-in.
exec cargo run --release --bin protonbuddy -- "$@"
