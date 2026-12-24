# Changelog

All notable changes to SnowCat will be documented in this file.

## [0.3.1] - 2026-12-24

### Improved
- **Zero-copy double-buffered SHM on GNOME Wayland:** Replaced per-frame Unix socket pixel copies with a ping-pong `mmap` shared-memory framebuffer (`MSG_FRAME_SHM`) and `GLib.MappedFile`, lowering CPU usage with zero tearing or extra RAM bloat.
- **Adaptive frame rate:** Runs at 30 FPS during active movement, dragging, and snowball bursts, drops to 15 FPS while calm/napping, and idles at ~8 Hz when hidden or paused.
- **Dirty-rect clearing & tighter Wayland damage:** `FrameBuffer` now clears only the previous frame's dirty bounding box, optimizes `draw_soft_dot` squared-distance checks, and submits minimal `damage_buffer` regions on `wlr-layer-shell`.
- **README demo:** Added an animated demo GIF to `README.md`.

### Fixed
- **GNOME Wayland drag release bug:** Added a full-stage invisible drag catcher and global pointer button-state failsafe in `extension.js` so dragging the cat outside a window or over another Wayland window always releases cleanly instead of sticking mid-air.
- **Disposed actor warning:** Guarded tracked `MetaWindowActor` disconnect on `destroy` to eliminate disposed-object warnings in GNOME Shell logs.

## [0.3.0] - 2026-12-23

### Added
- **GNOME Wayland support (GNOME Shell 45–50):** Included a native GNOME Shell extension (`gnome-extension/snowcat@snowcat.dev`) and installer (`installer/install-gnome-extension.sh`) that tracks both native Wayland and XWayland windows, renders the click-through overlay directly in Mutter, and provides a native top-bar tray icon with full menu and palette-matched cat icon (no AppIndicator extension required).
- **Cross-DE Linux Wayland support (`wlr-layer-shell`):** Added a shared `zwlr_layer_shell_v1` Wayland overlay backend with native compositor trackers for **Hyprland** (IPC), **Sway** (`i3-ipc`), and **KDE Plasma Wayland** (KWin D-Bus window bridge script + `installer/install-kwin-script.sh`).
- **Automatic heavy snow shedding:** When snow piles exceed `10.5px` (e.g., while the cat is napping or far away on wide windows), heavy peaks naturally slump and shed falling snow chunks on their own.
- **MIT License:** Added `LICENSE`.

### Improved
- **Smarter snow-clearing direction:** Replaced single-peak target selection with a prefix-sum sweep scorer (`snow_cleared / (push_dist + walk_dist + 12)`) so the cat starts from the inner edge of large snow banks and sweeps the entire pile off the nearest edge in one pass.
- **Zero-lag window dragging on GNOME Wayland:** Synchronized overlay position directly to Mutter's live `frame_rect` and `MetaWindowActor` signals, preventing stale IPC coordinates from pulling the overlay behind the window during fast drags.
- **Reliable autostart on GNOME Wayland:** Added startup retry when connecting to the GNOME Shell extension socket so login autostart waits for GNOME Shell to finish enabling extensions.
- **English-only codebase:** Standardized all runtime error and log messages in English.

## [0.2.0] - 2026-03-01

### Added
- Pure-CPU renderer with single-instance lock, low RAM usage, and full visual effects.
- Windows (Win32) and Linux (X11 / XWayland) overlay support, system tray, autostart, and 4 cat palettes.
