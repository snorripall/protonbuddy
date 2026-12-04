# ProtonBuddy Product Requirements Document

## Overview
ProtonBuddy is a desktop application designed for Linux gamers to automatically configure optimal launch options and parameters for their games. It is a pure Rust GPUI app: core business logic and the native UI live in the same crate, with no webview.

## Core Features

### Steam Game Integration
- **Game Scanning**: Automatically detect and scan all installed Steam games on the user's system
- **Launch Parameter Optimization**: Analyze game data to identify and apply the best launch parameters for each game
- **VDF File Management**: Read from and write to Steam's VDF (Valve Data Format) configuration files to modify launch options

### System Integration
- **Package Detection**: Check for installed gaming-related packages such as MangoHUD and GameMode/GameModeD
- **Distribution Detection**: Identify the Linux distribution to determine appropriate performance tools (e.g., gamemoded vs. game mode)

### Performance Monitoring
- **MangoHUD Integration**: Optionally collect and store game performance statistics using MangoHUD via launch parameters for the games. 
- **Performance Tracking**: Monitor performance changes over time to identify:
  - Impacts from system updates or library changes
  - Effects of game updates on performance
  - Improvements or regressions from launch parameter modifications

## Technical Architecture
- **Core library**: Rust modules for Steam integration, file parsing, optimization, and performance monitoring (`app/src/`)
- **UI**: GPUI views and state entities in `app/src/ui/`
- **CLI**: Standalone `protonbuddy-cli` binary sharing the core library

## User Benefits
- Simplified game optimization without manual configuration
- Performance tracking to maintain optimal gaming experience
- Distribution-aware tool selection for maximum compatibility
- Historical performance data for troubleshooting and optimization
