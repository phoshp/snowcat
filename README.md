<p align="center">
  <img src="assets/icon.png" alt="SnowCat" width="64" height="64" />
</p>

<h1 align="center">snowcat</h1>

<p align="center">
  A lightweight desktop pet in Rust with <code>wgpu</code> shaders. Snow falls onto the top edge of your active window, and a pixel-art cat climbs onto it and rolls snowballs off the sides.
</p>

Supports **Windows (Win32)** and **Linux (X11 / XWayland)**.

## Features

- **Event-driven window tracking:** Follows the active window with `SetWinEventHook` (Windows) and `StructureNotify` (X11), auto-hides on fullscreen apps and popups, and sits along the titlebar bottom when maximized or near the top of the screen
- **Per-window snow memory:** Remembers each window's snow level when switching between windows
- **Cat behavior:** Climbs up from behind new windows, rolls growing snowballs that shatter off the edges, naps regularly, and panics in the opposite direction when you narrow the window from the left or right
- **Click-through overlay:** Only the cat and open context menu capture mouse input
  - **Left-click:** Pet (petting repeatedly puts the cat to sleep)
  - **Double-click:** Happy snow burst
  - **Drag & drop:** Move the cat or drop it onto another window
  - **Right-click:** Quick menu (`Cat` color, `Clear Snow`, `Pause`/`Resume`, `Quit`)
- **System tray & autostart:** Custom tray icon, **Start at Login** enabled by default, 4 cat palettes (`Orange Tabby`, `Black`, `White`, `Tuxedo`), and persistent `config.toml`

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
