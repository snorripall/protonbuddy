# Proton Buddy

**Max FPS. Zero tinkering.**

A native Linux app, written in Rust. It configures Steam games for the PC you
have. No forum digging, no guessing launch flags.

Built with [GPUI](https://www.gpui.rs/), with no webview. Currently an early alpha
(`0.1.0-alpha.1`).

![Proton Buddy games library showing installed Steam games with cover art, setup status, DLSS badges and launch buttons](docs/images/games-library.png)

## Why Proton Buddy?

**Same game. Different PC. Different result.**

Linux does not have one Proton setup that fits everyone. Your distro, kernel, GPU
driver, and Proton version all change how a game runs. A flag that fixes a stutter
on someone else's machine can do nothing on yours, or make it worse. Copying a
forum post is how an evening disappears.

Proton Buddy finds your installed games, shows how each one is set up, and keeps
every launch option visible when you want to change it.

## Core features

The library, and the screen behind each game.

- **Automatic game library:** discovers your Steam libraries and installed games,
  filters out Proton, runtimes and tools, and shows cover art, playtime, setup
  status and DLSS generation. Launch any game through Steam from its card.
- **Edit the settings yourself:** toggle GameMode, `DXVK_ASYNC`, ESYNC, the
  Proton graphics backend and NVIDIA API support. Set the VRAM amount reported to
  the game, with the number in view.
- **The line Steam will run:** the editor writes one launch command. Environment
  variables, wrappers, and arguments stay readable, with `%command%` where the
  game goes: variables and wrappers before it, arguments after. Copy it or
  dry-test it.
- **Add your own overrides:** an environment variable, a wrapper such as MangoHud,
  or a launch argument such as `-novid`. What the app manages and what you added
  are listed apart.
- **Careful saving:** Proton Buddy writes to Steam's `localconfig.vdf`, keeps a
  backup, and asks what to do when its saved options differ from Steam's.
- **Optimization suggestions:** optional, hardware-aware recommendations. Nothing
  is applied automatically.
- **DLSS management:** upscaling is a model you pick, not a hidden preset. See
  which DLSS libraries a game has installed, switch to a verified release of Super Resolution, Frame Generation or Ray Reconstruction,
  and restore the original files.
- **Performance history:** per-game charts and change detection for FPS sessions
  stored in Proton Buddy's local database. The app does not record new sessions
  from the UI yet.
- **Comfort and privacy:** light and dark themes, and telemetry that is opt-in
  and can be turned off in Settings.
- **Command line:** a standalone `protonbuddy-cli` with no GUI dependencies.

> Close a game before changing its launch options or DLSS files. Settings and
> installed DLLs alone do not prove that a feature is active or that FPS improved.

## Quick start

On x86_64 Linux, download the [latest AppImage](https://github.com/snorripall/protonbuddy/releases/latest/download/ProtonBuddy-x86_64.AppImage)
or choose another package from the [latest release](https://github.com/snorripall/protonbuddy/releases/latest).
To build from source:

### 1. Install prerequisites

You need Rust and Cargo (the toolchain is pinned in
`src-tauri/rust-toolchain.toml`), Steam, and the GPUI system libraries:

| Distribution | Command |
|---|---|
| Arch / CachyOS | `sudo pacman -S vulkan-icd-loader wayland libxcb libxkbcommon fontconfig freetype2` |
| Ubuntu / Debian | `sudo apt install libvulkan1 libwayland-dev libxcb1-dev libxkbcommon-dev libfontconfig-dev libfreetype-dev` |
| Fedora | `sudo dnf install vulkan-loader wayland-devel libxcb-devel libxkbcommon-devel fontconfig-devel freetype-devel` |

You also need a working Vulkan driver and an X11 or Wayland session. GameMode and
NVIDIA utilities are optional.

### 2. Run the app

```bash
./start.sh
```

The launcher works from any directory, builds the optimized release profile and
rebuilds only when needed. The first build can take several minutes.

To run it without the launcher:

```bash
cd src-tauri && cargo run --release --bin protonbuddy
```

## Command line

Build the CLI without GUI dependencies:

```bash
cd src-tauri
cargo build --bin protonbuddy-cli --release --no-default-features
./target/release/protonbuddy-cli scan
```

| Subcommand | Purpose |
|---|---|
| `scan` | List installed games (`--format table`, `json` or `yaml`) |
| `optimize <game_id>` | Suggest launch options for a game |
| `list-launch-options` | List known launch options |
| `parse-vdf <path>` | Parse a Steam VDF file |
| `write-vdf <game_id> <params> <path>` | Write launch options to a VDF file |
| `log-test` | Test logging |

During development, use `cargo run --bin protonbuddy-cli -- <subcommand>` from
`src-tauri/`.

## Troubleshooting

### NVIDIA / Wayland rendering freeze

On NVIDIA with XWayland available, `./start.sh` uses XWayland to avoid a native
Wayland presentation freeze. Set `PROTONBUDDY_USE_WAYLAND=1` to opt into native
Wayland. Existing Vulkan driver overrides are preserved.

If clicks arrive but the window stops updating and the logs repeat
`Acquire failed because the surface is out of date`, GPUI's Vulkan swapchain is no
longer presenting frames. As a temporary workaround, use Mesa's software Vulkan
driver for this launch:

```bash
VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json ./start.sh
```

This requires the Mesa lavapipe ICD at that path and renders the UI on the CPU.
Your NVIDIA driver and system-wide Vulkan configuration are unchanged.

## Packaging

<details>
<summary><strong>Build AppImage, Debian, RPM, Snap and Arch packages</strong></summary>

Building the AppImage needs x86_64 Linux, Docker and network access. The other
formats package that same verified application payload:

```bash
bash scripts/package-appimage.sh
(cd dist/alpha && sha256sum -c ProtonBuddy-0.1.0-alpha.1-x86_64.AppImage.sha256)

bash scripts/package-deb.sh
bash scripts/package-rpm.sh
bash scripts/package-snap.sh
bash packaging/aur/package-aur.sh 0.1.0-alpha.1
```

Output goes to `dist/alpha/`. The build pins the Ubuntu and Rust images and checks
the downloaded linuxdeploy, appimagetool and runtime binaries against fixed
SHA-256 values.

Run the AppImage as a normal user. Without FUSE, add
`--appimage-extract-and-run`. The x86_64 build targets Ubuntu 22.04's GLIBC 2.35
baseline, but Ubuntu 22.04 desktop rendering is unverified (the window stayed
black with software rendering). The `.deb` and `.rpm` still need a compatible
host Vulkan driver, display session, XKB data and fonts.

The Snap needs snapd and classic confinement to reach arbitrary Steam libraries:
`sudo snap install --dangerous --classic dist/alpha/protonbuddy_0.1.0-alpha.1_amd64.snap`.
An installed Snap launch is unverified and Snap Store approval has not been
granted. The AUR recipe needs a public release URL and an owner-selected license
before submission. No Flatpak is provided.

On each push to `main`, release CI tests the Linux packages and publishes a
GitHub Release. It starts at the Cargo version and advances the alpha counter
(or patch number for a stable version) as tags are used. The annotated tag
includes any Cargo version update; CI does not push a bump commit to `main`.
Pushing a `v*` tag that matches the tagged Cargo version also releases that build.
CI uses `docs/releases/<version>.md` when present and generates notes otherwise.

The Latest release has stable download names: `ProtonBuddy-x86_64.AppImage`,
`protonbuddy-amd64.deb`, `protonbuddy-x86_64.rpm`, and `protonbuddy-amd64.snap`,
each with a matching `.sha256` file. Versioned downloads remain available.
On GitHub, versioned `.deb` and `.rpm` filenames use `.` where local filenames
use `~`; package versions themselves are unchanged.

</details>

## Reference

<details>
<summary><strong>How DLSS detection and version switching work</strong></summary>

### What you see

Game cards show a short generation label such as **DLSS 4** or **DLSS 4.5**, plus
the saved quality mode when it can be read. DLL versions and locations are under
**Installed details** in the editor. CLI scans in JSON and YAML include the full
`dlss` metadata. Each installed copy is listed; Proton Buddy does not guess which
one a game loads.

The library is sorted A-Z (case-insensitive) and rescans at startup and when you
return to Games. Cached results stay visible during the scan. Opening a game
inspects its DLLs, and installing or restoring updates the editor and overview.

| Feature | Library |
|---|---|
| Super Resolution | `nvngx_dlss.dll` |
| Frame Generation | `nvngx_dlssg.dll` |
| Ray Reconstruction | `nvngx_dlssd.dll` |

Versions come from each Windows DLL's **FileVersion** resource, read without
loading the DLL. Known NVIDIA SDK releases are mapped to their DLSS marketing
family; unknown and mixed releases are labelled as such. An installed capability
is not a driver override or proof of active rendering. Missing installations and
incomplete scans are distinguished from DLLs not found.

### Saved settings

Saved enabled/disabled settings are currently recognized only for **Cyberpunk
2077** in its library's default Proton prefix
(`steamapps/compatdata/1091500/pfx`). The detector handles the legacy DLSS
selection, the newer `ResolutionScaling` selector, DLAA, and the independent
`DLSSFrameGen` / `DLSS_D` flags. It checks all prefix users and leaves
conflicting, missing, malformed or unfamiliar settings unknown. Other games and
custom-prefix overrides report **Setting unknown**. DLL presence or an NVIDIA API
launch option never implies DLSS is enabled.

Saved settings describe configuration, not a live runtime check. Quality modes
(Quality, Balanced, Performance, Ultra Performance, Auto, DLAA) are separate from
model presets such as K, L, M or F. Unrecognized games show **Mode unknown**.

The adapter follows
[CDPR's settings-file location](https://support.cdprojektred.com/en/cyberpunk/pc/gameplay/issue/2407/i-am-experiencing-issues-with-controls),
a [legacy saved-settings example](https://pastebin.com/QU14T0rS) and the
[newer settings schema](https://gist.github.com/dav1k/97b69b26d598496a2bbc98cc1c90ced1).

### Selecting a version

Choosing a generation downloads and verifies it right away, or reuses a verified
cached release. Close the game and click **Save** to install it into every
matching DLL copy, including development copies. Downloads are checked for size,
SHA-256, PE architecture, component and accompanying license. **Restore original**
restores the saved original bytes and permissions of every managed copy, even
after several version switches.

Recommendations are based on the physical NVIDIA GPU, not a software UI renderer.
RTX 20/30 cards highlight DLSS 4 / preset K as a starting point, because
second-generation L/M models can cost more on them. RTX 40/50 cards highlight
DLSS 4.5. These follow NVIDIA guidance, not per-game benchmarks. Frame generation
requires RTX 40/50, and multi-frame generation requires RTX 50 plus game
integration. DLSS 5 is a separate game-integrated neural-rendering feature for
RTX 50 that this picker cannot add to arbitrary games.

</details>

<details>
<summary><strong>How the library filters out non-game items</strong></summary>

Steam installs more than games: Proton versions, Steam Linux Runtimes, tools such
as SteamVR, redistributables, SDKs and dedicated servers. Proton Buddy uses the
same app type Steam uses for its own library filters:

1. Read `appmanifest_<appid>.acf` files to list installed items (name, path,
   size).
2. Parse the binary `appcache/appinfo.vdf` for each app's metadata.
3. Check the app's `type` field.
4. Keep only `game`, `demo` and `beta`.

Types such as `tool`, `dlc`, `software`, `video` and `hardware` are excluded, so
new tools and compatibility layers are filtered without a hardcoded list. Per-user
settings such as launch options live in
`userdata/<id>/config/localconfig.vdf`.

</details>
