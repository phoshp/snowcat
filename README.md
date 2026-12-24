<p align="center">
  <img src="assets/icon.png" alt="SnowCat" width="64" height="64" />
</p>

<h1 align="center">snowcat</h1>

<p align="center">
  A lightweight desktop pet written in Rust. Snow falls onto the top edge of your active window, and a pixel-art cat climbs onto it and rolls snowballs off the sides.
</p>

<p align="center">
  <img src=".github/snowcat_final.gif" alt="SnowCat Demo" />
</p>

Supports **Windows (Win32)** and **Linux** (**GNOME Wayland**, **KDE Plasma Wayland**, **Hyprland**, **Sway**, and **X11 / XWayland**).

## Features

- **Event-driven window tracking:** Follows the active window on Win32 (`SetWinEventHook`), X11 (`StructureNotify`), GNOME Wayland (GNOME Shell extension), KDE Plasma Wayland (`wlr-layer-shell` + KWin script), and Hyprland/Sway (`wlr-layer-shell` + native compositor IPC). Auto-hides on fullscreen apps and popups, and sits along the titlebar bottom when maximized or near the top of the screen
- **Per-window snow memory:** Remembers each window's snow level when switching between windows
- **Cat behavior:** Climbs up from behind new windows, rolls growing snowballs that shatter off the edges, naps regularly, and panics in the opposite direction when you narrow the window from the left or right
- **Click-through overlay:** Only the cat and open context menu capture mouse input
  - **Left-click:** Pet (petting repeatedly puts the cat to sleep)
  - **Double-click:** Happy snow burst
  - **Drag & drop:** Move the cat or drop it onto another window
  - **Right-click:** Quick menu (`Cat` color, `Clear Snow`, `Pause`/`Resume`, `Quit`)
- **System tray & autostart:** Custom tray icon (native top-bar indicator on GNOME, StatusNotifierItem/`ksni` on KDE/Waybar/X11, Win32 tray on Windows), **Start at Login** enabled by default, 4 cat palettes (`Orange Tabby`, `Black`, `White`, `Tuxedo`), and persistent `config.toml`

## Build & Run

Requires [Rust](https://rustup.rs/).

```bash
cargo run --release
```

### Linux Wayland Setup

- **Hyprland & Sway:** Works out of the box via `wlr-layer-shell` + native IPC.
- **GNOME Wayland (45–50):** Install the included GNOME Shell extension, log out and back in, then enable it:
  ```bash
  ./installer/install-gnome-extension.sh
  gnome-extensions enable snowcat@snowcat.dev
  ```
- **KDE Plasma Wayland:** Install the included KWin window bridge script:
  ```bash
  ./installer/install-kwin-script.sh
  ```
- **X11 (XFCE, MATE, Cinnamon, i3, bspwm, etc.):** Works out of the box.

## Config

Saved automatically at:
- **Linux:** `~/.config/snowcat/config.toml`
- **Windows:** `%APPDATA%\snowcat\snowcat\config\config.toml`
