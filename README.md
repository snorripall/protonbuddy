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
