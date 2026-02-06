# ProtonBuddy

A Tauri-based desktop application for Linux gaming optimization with Vue.js frontend.

## Prerequisites

- Rust and Cargo installed
- Tauri CLI: `cargo install tauri-cli`
- Node.js and npm for frontend (if building with frontend)

## Building and Running

### Building the Tauri App

To build the desktop application:

```bash
cargo tauri build
```

This creates a release build in src-tauri/target/release/bundle/.

### Building the CLI

To build the standalone CLI tool:

```bash
cargo build --bin protonbuddy-cli --release --no-default-features
```

The executable will be in src-tauri/target/release/protonbuddy-cli.

### Running the Tauri App

For development:

```bash
cargo tauri dev
```

For running the built app, locate the executable in the bundle directory and run it directly.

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
