# ProtonBuddy Product Requirements Document

## Overview
ProtonBuddy is a desktop application designed for Linux gamers to automatically configure optimal launch options and parameters for their games. Built using the Tauri framework, it combines a Rust backend for core business logic with a Vue.js frontend for the user interface.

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
- **Backend**: Rust (Tauri) for system interactions, file parsing, and performance monitoring
- **Frontend**: Vue.js for the user interface
- **Current State**: Basic UI framework in place, ready for feature implementation

## User Benefits
- Simplified game optimization without manual configuration
- Performance tracking to maintain optimal gaming experience
- Distribution-aware tool selection for maximum compatibility
- Historical performance data for troubleshooting and optimization
