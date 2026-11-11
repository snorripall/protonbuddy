# ProtonBuddy

A native GPUI desktop application for Linux gaming optimization, written in Rust.

## Prerequisites

- Rust and Cargo installed (stable toolchain, pinned via `rust-toolchain.toml`)
- Linux system dependencies for GPUI (Vulkan, Wayland/X11, fonts):
  - Arch/CachyOS: `sudo pacman -S vulkan-icd-loader wayland libxcb libxkbcommon fontconfig freetype2`
  - Ubuntu/Debian: `sudo apt install libvulkan1 libwayland-dev libxcb1-dev libxkbcommon-dev libfontconfig-dev libfreetype-dev`
  - Fedora: `sudo dnf install vulkan-loader wayland-devel libxcb-devel libxkbcommon-devel fontconfig-devel freetype-devel`

## Building and Running

### Early alpha AppImage

Download `ProtonBuddy-0.1.0-alpha.1-x86_64.AppImage` and its `.sha256` file
into the same directory. Verify and launch without installing the application:

```bash
sha256sum -c ProtonBuddy-0.1.0-alpha.1-x86_64.AppImage.sha256
chmod +x ProtonBuddy-0.1.0-alpha.1-x86_64.AppImage
./ProtonBuddy-0.1.0-alpha.1-x86_64.AppImage
```

On systems without FUSE support, use
`./ProtonBuddy-0.1.0-alpha.1-x86_64.AppImage --appimage-extract-and-run`
instead. The AppImage runs as your user without an installer or Cargo. It
bundles the app and its ordinary linked libraries; your system still provides
the Vulkan driver, a working X11 or Wayland session, XKB keyboard data, fonts
and Steam. MangoHUD, GameMode and NVIDIA utilities are optional host tools.
The x86_64 build uses Ubuntu 22.04's GLIBC 2.35 baseline; other CPU
architectures and older GLIBC
versions are not supported. Do not assume that packaging proves every GPU,
game or distribution works. Close a game before changing launch options or
installed upscaler files; upscaler downloads are separate from the AppImage.
The local pre-tag build rendered on the build host, Fedora 44 and current Arch Linux
under X11 with software Vulkan. Its Ubuntu 22.04 window remained black under
Mesa 22 software rendering in Xvfb; Ubuntu 22.04 desktop rendering remains
unverified.
The installed Debian package rendered and opened Libraries on Ubuntu 24.04;
the RPM did so on Fedora 44, and a locally built AUR package did so on Arch.
The Snap's extracted launcher ran, but a snapd-installed launch is unverified.
These checks used artifacts built from the previously dirty working tree;
the tagged workflow rebuilds them with pinned Rust 1.93.1. Check that draft's
artifacts before publishing. See the release notes for the exact test scope.

To build the public artifact from source on an x86_64 Linux machine with
Docker and network access:

```bash
bash scripts/package-appimage.sh
(cd dist/alpha && sha256sum -c ProtonBuddy-0.1.0-alpha.1-x86_64.AppImage.sha256)
```

The build pins the Ubuntu and Rust images and verifies the downloaded
linuxdeploy, appimagetool and runtime binaries against fixed SHA-256 values.
It places the AppImage and checksum in `dist/alpha/`. See
`docs/releases/0.1.0-alpha.1.md` for the alpha's scope and limits.

### Debian, RPM, Snap, and Arch packages

Build the AppImage first, then package that exact verified application
payload for the distribution:

```bash
bash scripts/package-appimage.sh
bash scripts/package-deb.sh
bash scripts/package-rpm.sh
bash scripts/package-snap.sh
bash packaging/aur/package-aur.sh 0.1.0-alpha.1
```

The scripts place a Debian package, an RPM, a Snap, and an AUR `PKGBUILD`
with its `.SRCINFO` in `dist/alpha/`. The `.deb` and `.rpm` install a native
launcher, desktop entry, icon, executable, and private linked libraries.
They still need a compatible host Vulkan driver, display session, XKB data,
and fonts. The Snap requires snapd; local installation uses
`sudo snap install --dangerous --classic dist/alpha/protonbuddy_0.1.0-alpha.1_amd64.snap`.
Classic confinement is required for arbitrary Steam libraries and game files;
Snap Store approval has not been granted. An isolated snapd installation
timed out fetching Store prerequisites, so an installed Snap launch is not
yet verified. The AUR recipe names the release asset and its checksum, but
submission requires a public release URL and an owner-selected license.
No Flatpak is provided.

On a clean tagged commit, `.github/workflows/release-linux.yml` builds and
inspects all formats, checks the rendered desktop on a Linux runner, generates
`SHA256SUMS`, and creates an **unpublished draft** GitHub release. A release
tag must match the version in `src-tauri/Cargo.toml`. Publishing the draft,
registering the Snap, and submitting the AUR recipe remain separate actions.
The Ubuntu 22.04 software-rendering limitation above applies regardless of
package format.

### Running the GPUI App

From the repository root, run:

```bash
./start.sh
```

The launcher works from any directory, builds the current local source in the
optimized release profile, and rebuilds only when needed. It uses the system's
Vulkan driver instead of forcing CPU rendering. On NVIDIA with XWayland available,
it uses XWayland to avoid the native Wayland presentation freeze below.
Set `PROTONBUDDY_USE_WAYLAND=1 ./start.sh` to opt into native Wayland.
Existing Vulkan driver overrides are preserved.

To run directly with the system's default Vulkan driver:

```bash
cd src-tauri && cargo run --release --bin protonbuddy
```

This opens the native window (1000x700, titled "Proton Buddy") with the games grid,
per-game edit view, performance monitoring, and settings. First build may take several
minutes while GPUI compiles.

### NVIDIA/Wayland rendering freeze

If clicks arrive but the window stops updating and the logs repeat
`Acquire failed because the surface is out of date`, GPUI's Vulkan swapchain is
no longer presenting frames. A temporary workaround is to use Mesa's software
Vulkan driver for this launch:

```bash
VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json ./start.sh
```

This requires the Mesa lavapipe ICD at the shown path and renders the app's UI
on the CPU. The NVIDIA driver and system-wide Vulkan configuration are unchanged.

### Building the CLI

To build the standalone CLI tool (no GUI dependencies):

```bash
cargo build --bin protonbuddy-cli --release --no-default-features
```

The executable will be in src-tauri/target/release/protonbuddy-cli.

### Running the CLI

For development:

```bash
cargo run --bin protonbuddy-cli -- [subcommand]
```

For example:

```bash
cargo run --bin protonbuddy-cli -- scan
```

For the built version:

```bash
./src-tauri/target/release/protonbuddy-cli [subcommand]
```

Available subcommands: scan, parse-vdf <path>, write-vdf <game_id> <params> <path>, optimize <game_id>, list-launch-options, log-test.

## Per-game DLSS information

Game cards show a concise generation label such as **DLSS 4** or **DLSS 4.5**,
plus the saved quality mode when it can be read. DLL versions and locations are
in **Installed details** in the editor, not on the overview.
The CLI scan retains full installed DLSS information.
The game library displays titles in case-insensitive ascending (A-Z) order.
The library scans automatically at startup and when returning to Games.
Cached results stay visible while fresh discovery runs in the background.
Opening a game automatically inspects its installed DLLs, and installation
or restoration automatically updates both the editor and overview.
JSON and YAML scans include the full `dlss` metadata; the detail panel lists
each installed copy rather than guessing which copy a game loads.

- **Super Resolution:** `nvngx_dlss.dll`
- **Frame Generation:** `nvngx_dlssg.dll`
- **Ray Reconstruction:** `nvngx_dlssd.dll`

Versions come from Windows DLL **FileVersion** resources, read on Linux without
loading the DLL. Known NVIDIA SDK releases are mapped separately to their DLSS
marketing family; unknown and mixed releases are labelled explicitly. Installed
capability is not a driver override or proof of active rendering.
Missing installations and incomplete scans are distinguished from DLLs not found;
unreadable or unrecognized version resources remain unknown.

Saved enabled/disabled settings are currently recognized for **Cyberpunk 2077**
in its own library's default Proton prefix (`steamapps/compatdata/1091500/pfx`).
The detector handles the legacy DLSS selection, the newer `ResolutionScaling`
selector, DLAA, and independent `DLSSFrameGen`/`DLSS_D` flags. It checks all prefix
users and leaves conflicting, missing, malformed, or unfamiliar settings unknown.
Other games and explicit custom-prefix overrides report **Setting unknown**.
DLL presence or an NVIDIA API launch option never implies DLSS is enabled.
Saved settings describe configuration, not a live runtime check. Quality,
Balanced, Performance, Ultra Performance, Auto, and DLAA are separate from
model presets such as K, L, M, or F. Unrecognized games remain **Mode unknown**.

### Selecting a DLSS version

The editor offers verified catalog releases by feature: Super Resolution,
Frame Generation, or Ray Reconstruction. Selecting a generation immediately
downloads and verifies it without a prompt, or reuses an already verified cached
release. Close the game and click **Save** to install the selection into every
matching DLL copy, including development copies. No DLL path selection or
installation dialog is required; **Installed details** is a read-only list.
Downloads verify size, SHA-256, PE architecture, component, and accompanying
license. **Restore original** restores every managed copy's saved original bytes
and permissions, including after several version switches.

Recommendations use the physical NVIDIA GPU, not the software UI renderer.
RTX 20/30 cards highlight DLSS 4 / preset K as a starting point for upscaling,
because second-generation L/M models can cost more on those cards. RTX 40/50
cards highlight DLSS 4.5. These are NVIDIA-guidance recommendations, not
per-game benchmark results. Frame generation requires RTX 40/50, and
multi-frame generation requires RTX 50 plus game integration.
DLSS 5 is a separate game-integrated neural-rendering feature for RTX 50,
not an upgrade that this DLL picker can add to arbitrary games.

The adapter follows [CDPR's settings-file location](https://support.cdprojektred.com/en/cyberpunk/pc/gameplay/issue/2407/i-am-experiencing-issues-with-controls),
a [legacy saved-settings example](https://pastebin.com/QU14T0rS), and the
[newer settings schema](https://gist.github.com/dav1k/97b69b26d598496a2bbc98cc1c90ced1).

## Steam Library Item Types

Steam installations contain various types of items beyond games. ProtonBuddy filters out non-game items to show only actual games in your library.

### Item Categories

| Category | Description | Examples |
|----------|-------------|----------|
| **Games** | Actual playable games | Balatro, Half-Life 2, etc. |
| **Proton** | Compatibility layers for running Windows games on Linux | Proton 9.0, Proton Experimental, Proton GE |
| **Steam Linux Runtime** | Container environments for Linux games | Steam Linux Runtime 2.0 (Soldier), Steam Linux Runtime 3.0 (Sniper) |
| **Tools** | Utility applications | Lossless Scaling, SteamVR |
| **Redistributables** | Shared libraries required by multiple games | Steamworks Common Redistributables, Microsoft Visual C++ Redistributables |
| **SDKs** | Software development kits | Various game SDKs |
| **Dedicated Servers** | Server software for multiplayer games | Game-specific server binaries |

### How Filtering Works

ProtonBuddy reads Steam's `appinfo.vdf` file (located in `Steam/appcache/`) to determine the actual app type for each installed item. This is the same method Steam uses for its library filters.

**App Types recognized by Steam:**

| Type | Description | Included in Game List? |
|------|-------------|------------------------|
| `game` | Full games | Yes |
| `demo` | Demo versions | Yes |
| `beta` | Beta versions | Yes |
| `tool` | Tools (Proton, runtimes) | No |
| `dlc` | Downloadable content | No |
| `software` | Software applications | No |
| `video` | Videos/movies | No |
| `hardware` | Hardware | No |

This approach is **generic and future-proof** - when new tools or compatibility layers are released, they are automatically filtered out based on their actual type from Steam's database.

### Technical Implementation

The filtering works by:

1. Reading `appmanifest_<appid>.acf` files to get the list of installed items
2. Parsing `appcache/appinfo.vdf` (binary VDF format) to get each app's metadata
3. Checking the `type` field in the app metadata
4. Including only items with types: `game`, `demo`, or `beta`

**Key Files:**
- `appmanifest_<appid>.acf`: Contains installation metadata (name, path, size)
- `appcache/appinfo.vdf`: Contains app metadata including the type field
- `userdata/<id>/config/localconfig.vdf`: Contains user-specific settings like launch options
