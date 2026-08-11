# AI Rules for ProtonBuddy Development

## Overview
These rules govern AI-assisted development of ProtonBuddy, a native GPUI desktop application for Linux gaming optimization. The project is pure Rust: the GPUI UI layer lives in `src-tauri/src/ui/` and reuses the pure-Rust core library (Steam integration, launch parameter optimization, performance monitoring) directly — no webview, no IPC.

## Security & Privacy
- NEVER introduce code that logs, stores, or transmits sensitive information (API keys, user credentials, Steam data)
- Always validate file paths and user inputs to prevent path traversal attacks
- Use secure defaults for system permissions and file access
- Implement proper error handling that doesn't expose internal system details

## Code Quality Standards
- Follow Rust conventions: use rustfmt, clippy, and standard naming patterns
- UI views use GPUI entities implementing `Render`; state entities wrap the core library
- Maintain consistent code structure: views render state, state entities own async loading (background executor), core modules do pure logic
- Use meaningful variable/function names, add comments only when necessary
- Check package.json/Cargo.toml before adding new dependencies
- Document rationale for new dependencies in comments or PRs

## Architecture Guidelines
- Core library (`src-tauri/src/`): models, steam, config, optimization, performance, system, params, utils — pure Rust, behaviorally stable
- Command glue (`src-tauri/src/commands.rs`): shared functions used by both the CLI and the GPUI state entities
- UI layer (`src-tauri/src/ui/`): app shell, views, state entities, settings persistence — GPUI only, no Tauri/webview code
- All blocking I/O (SQLite, VDF, filesystem, HTTP) MUST run on the background executor, never in render
- Use existing crates for Steam operations; GPUI 0.2.x + gpui-component 0.5.x pinned from crates.io (no git deps)

## GPUI App Structure
- `src-tauri/src/main.rs` — app entry (window 1000x700, title "Proton Buddy")
- `src-tauri/src/ui/app.rs` — root view, navigation, theme from settings
- `src-tauri/src/ui/state.rs` — entities wrapping the core library (games, system info, performance)
- `src-tauri/src/ui/settings.rs` — JSON settings at `$XDG_DATA_HOME/protonbuddy/settings.json`
- Views emit events (e.g. `OpenGameEdit`) that the shell subscribes to for navigation

## Testing & Validation
- Run `cargo check` and `cargo clippy` after Rust changes
- Run `cargo test` in `src-tauri/`; fixtures live in `src-tauri/tests/fixtures/`
- Test on multiple Linux distributions when possible
- Validate Steam VDF parsing with real game data

## Performance Considerations
- Optimize for gaming workloads: minimize latency, efficient file I/O
- Use async operations (background executor) for non-blocking UI
- Profile performance impact of launch parameter modifications
- Consider memory usage for large game libraries

## Linux-Specific Requirements
- Handle different package managers (apt, pacman, dnf) for MangoHUD/GameMode detection
- Respect user permissions and system integration patterns
- Test on major distributions: Ubuntu, Fedora, Arch
- Follow FHS (Filesystem Hierarchy Standard) for file operations
- GPUI on Linux needs Vulkan + wayland/xcb/xkbcommon/fontconfig/freetype (see README)

## CLI Implementation
The CLI has been separated into a standalone executable for testing and command-line usage.

- **cli.rs**: Dedicated entry point in src-tauri/src/cli.rs for the CLI, using clap crate for argument parsing.
- **Shared Logic**: Common functionality is maintained in lib.rs / commands.rs for reuse between the CLI and the GPUI app.
- **Build Target**: [[bin]] section in Cargo.toml defines 'protonbuddy-cli' with path 'src/cli.rs'.
- **Usage**: Build with 'cargo build --bin protonbuddy-cli --release --no-default-features' to avoid GPUI dependencies. Examples: 'protonbuddy-cli scan' to list games, 'protonbuddy-cli optimize <game_id>' for parameter suggestions.

This separation allows independent CLI development and reduces build time for CLI-only use cases.


## Test data

### Steam config
You can find the linux Steam configuration file at `src-tauri/tests/fixtures/localconfig.vdf`.
