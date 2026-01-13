# AI Rules for ProtonBuddy Development

## Overview
These rules govern AI-assisted development of ProtonBuddy, a Tauri-based desktop application for Linux gaming optimization. The project combines Rust backend for system operations with Vue.js frontend, focusing on Steam game integration, launch parameter optimization, and performance monitoring.

## Security & Privacy
- NEVER introduce code that logs, stores, or transmits sensitive information (API keys, user credentials, Steam data)
- Always validate file paths and user inputs to prevent path traversal attacks
- Use secure defaults for system permissions and file access
- Implement proper error handling that doesn't expose internal system details

## Code Quality Standards
- Follow Rust conventions: use rustfmt, clippy, and standard naming patterns
- Use Vue 3 Composition API with TypeScript for frontend components
- Maintain consistent code structure: separate business logic (Rust) from UI (Vue)
- Use meaningful variable/function names, add comments only when necessary
- Check package.json/Cargo.toml before adding new dependencies
- Document rationale for new dependencies in comments or PRs

## Architecture Guidelines
- Backend (Rust/Tauri): Handle system interactions, file parsing, Steam integration
- Frontend (Vue.js): Pure UI components, delegate heavy operations to backend
- Clear separation: IPC commands for backend calls, avoid direct system access from frontend
- Use existing crates: steamlocate, steamy-vdf, keyvalues-parser for Steam operations

## Tauri 2.0 App Structure and Navigation
- Follow the Tauri 2.0 architecture guidelines for optimal app structure: https://v2.tauri.app/concept/architecture/
- Organize the project with:
  - `src-tauri/` for Rust backend code (commands, plugins, system integration)
  - `src/` for Vue.js frontend code (components, views, state management)
  - `src-tauri/tauri.conf.json` for Tauri configuration
- Use IPC commands for secure communication between frontend and backend
- Implement proper error handling and async operations for non-blocking UI
- For Tauri documentation, examples, and best practices, use Context7 by resolving the library ID '/tauri-apps/tauri' and querying specific topics

## Testing & Validation
- Run `npm run lint` and `npm run typecheck` after Vue changes
- Run `cargo check` and `cargo clippy` after Rust changes
- Test on multiple Linux distributions when possible
- Validate Steam VDF parsing with real game data

## Performance Considerations
- Optimize for gaming workloads: minimize latency, efficient file I/O
- Use async operations for non-blocking UI
- Profile performance impact of launch parameter modifications
- Consider memory usage for large game libraries

## Linux-Specific Requirements
- Handle different package managers (apt, pacman, dnf) for MangoHUD/GameMode detection
- Respect user permissions and system integration patterns
- Test on major distributions: Ubuntu, Fedora, Arch
- Follow FHS (Filesystem Hierarchy Standard) for file operations

## CLI Implementation
The CLI has been separated into a standalone executable for testing and command-line usage.

- **cli.rs**: Dedicated entry point in src-tauri/src/cli.rs for the CLI, using clap crate for argument parsing.
- **Shared Logic**: Common functionality is maintained in lib.rs for reuse between the CLI and Tauri app.
- **Build Target**: New [[bin]] section in Cargo.toml defines 'protonbuddy-cli' with path 'src/cli.rs'.
- **Usage**: Build with 'cargo build --bin protonbuddy-cli --release --no-default-features' to avoid Tauri dependencies. Examples: 'protonbuddy-cli scan' to list games, 'protonbuddy-cli optimize <game_id>' for parameter suggestions.

This separation allows independent CLI development and reduces build time for CLI-only use cases.


## Test data

### Steam config
You can find the linux Steam configuration file at `src-tauri/tests/fixtures/localconfig.vdf`.
