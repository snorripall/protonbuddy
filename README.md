# Proton Buddy

![Proton Buddy](docs/images/logo-heart.png)

**Max FPS. Zero tinkering.**

Proton Buddy is a free, open-source Linux app that configures Steam games for
the PC you have. It finds your installed games, shows how each one is set up,
and keeps every launch option visible when you want to change it — no forum
digging, no guessing launch flags.

![Proton Buddy games library showing installed Steam games with cover art, setup status, DLSS badges and launch buttons](docs/images/games-library.png)

## Download

Get Proton Buddy from the website:

**[https://protonbuddy.app](https://protonbuddy.app)**

Packages are available for x86_64 Linux (AppImage, `.deb`, and others). Choose
the format that matches how you install software on your machine.

Source and issue tracking live on
[GitHub](https://github.com/snorripall/protonbuddy).

## Run on Linux

### AppImage

1. Download the AppImage from [protonbuddy.app](https://protonbuddy.app).
2. Make it executable and launch it:

```bash
chmod +x ProtonBuddy-x86_64.AppImage
./ProtonBuddy-x86_64.AppImage
```

If your system does not provide FUSE, run it with extract-and-run instead:

```bash
./ProtonBuddy-x86_64.AppImage --appimage-extract-and-run
```

### Debian / Ubuntu (`.deb`)

Download the `.deb` from [protonbuddy.app](https://protonbuddy.app), then
install it with your package manager (for example
`sudo apt install ./protonbuddy-amd64.deb`).

### Fedora / RHEL (`.rpm`)

Download the `.rpm` from [protonbuddy.app](https://protonbuddy.app), then
install it with your package manager (for example
`sudo dnf install ./protonbuddy-x86_64.rpm`).

### What you need

- A 64-bit (x86_64) Linux system
- [Steam](https://store.steampowered.com/about/) installed and set up
- A working GPU driver with Vulkan support
- An X11 or Wayland desktop session

GameMode, MangoHUD, and NVIDIA tooling are optional. Proton Buddy uses the
drivers and Proton version you already have; it does not replace them.

## What it does

- **Finds your Steam library** — discovers installed games (and skips Proton
  runtimes and tools), with cover art, playtime, setup status, and DLSS info.
  Launch games through Steam from the library.
- **Lets you edit launch options** — toggle GameMode, graphics backends, NVIDIA
  API support, and related settings. See the exact command Steam will run, add
  your own environment variables or wrappers (such as MangoHUD), and save with a
  backup of Steam's config.
- **Suggests optimizations** — optional, hardware-aware recommendations. Nothing
  is applied automatically.
- **Manages DLSS libraries** — inspect which DLSS files a game has, switch to a
  verified release, or restore the originals.
- **Keeps history locally** — per-game performance charts from sessions stored
  on your machine. Telemetry and crash/bug reporting are separate opt-ins and
  can be turned off in Settings. App logs and panic dumps stay on disk until
  you choose to send a report.

> Close a game before changing its launch options or DLSS files. Saved settings
> alone do not prove that a feature is active or that FPS improved.

## Steam Deck

The UI works on a Deck as well as a desktop monitor. Use the AppImage (or
another package from the site), then add Proton Buddy as a non-Steam game if you
want it in Gaming Mode.

## Troubleshooting

**Window opens but stops redrawing (NVIDIA + Wayland).**  
Try launching under X11 / XWayland, or from a regular X11 session. If the window
still freezes and you need a temporary workaround, Mesa's software Vulkan driver
can render the UI on the CPU (your NVIDIA driver for games is unchanged):

```bash
VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json ./ProtonBuddy-x86_64.AppImage
```

**AppImage will not start.**  
Confirm it is executable (`chmod +x …`). If FUSE is missing, use
`--appimage-extract-and-run` as shown above.

**Games are missing from the library.**  
Make sure Steam is installed for your user and that the games appear in Steam
itself. Then reopen Proton Buddy so it can rescan.

## Project

- Website and downloads: [protonbuddy.app](https://protonbuddy.app)
- Source and issues: [github.com/snorripall/protonbuddy](https://github.com/snorripall/protonbuddy)
