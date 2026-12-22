# snowcat

A lightweight desktop pet written in Rust with `wgpu` shaders. Snow falls onto the top edge of your active window, and a pixel-art cat climbs onto it and rolls snowballs off the sides.

Supports **Windows (Win32)** and **Linux (X11 / XWayland)**.

## Features

- Tracks the active window at 60 FPS (auto-hides on fullscreen apps and popups; sits along the titlebar bottom when maximized or near the top of the screen)
- Click-through overlay; only the cat and open menu capture mouse input
- Left-click to pet, double-click for a happy burst, drag-and-drop onto another window, right-click for menu
- System tray icon, Start at Login (enabled by default), and persistent `config.toml` (4 cat palettes)

## Build & Run

Requires [Rust](https://rustup.rs/).

```bash
cargo build --release
```

- **Linux:** `./target/release/snowcat` (requires an X11 compositor for transparency)
- **Windows:** `.\target\release\snowcat.exe`

## Config

Saved automatically at:
- **Linux:** `~/.config/snowcat/config.toml`
- **Windows:** `%APPDATA%\snowcat\snowcat\config\config.toml`
