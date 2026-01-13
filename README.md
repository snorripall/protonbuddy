# ProtonBuddy

A Tauri-based desktop application for Linux gaming optimization with Vue.js frontend.

## Building

### Tauri App
```bash
cd src-tauri
cargo build --release
```

### CLI Tool
```bash
cd src-tauri
cargo build --bin protonbuddy-cli --release --no-default-features
```
