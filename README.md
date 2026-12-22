# snowcat

A lightweight desktop pet written in Rust. Snow falls onto the top edge of your active window, and a pixel-art cat walks along it to shovel the snow off the sides.

Supports **Windows (Win32)** and **Linux (X11 / XWayland)**.

## Features

- Tracks the active window (auto-hides on fullscreen apps, sits on the top bar when maximized)
- Click-through overlay; only the cat and open menu capture mouse input
- Left-click to pet, double-click to toggle the Santa hat, drag-and-drop onto another window, right-click for settings
- System tray menu and persistent `config.toml` (5 cat palettes, 3 snow levels, 1x–3x scale)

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
