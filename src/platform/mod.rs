use crate::config::AppConfig;
use crate::menu::{MenuAction, Rect};
use crate::renderer::FrameBuffer;
use std::sync::mpsc::Sender;

#[cfg(target_os = "linux")]
pub mod linux_gnome_wayland;

#[cfg(target_os = "linux")]
pub mod linux_layer_shell;

#[cfg(target_os = "linux")]
pub mod linux_window_trackers;

#[cfg(target_os = "linux")]
pub mod linux_x11;

#[cfg(target_os = "windows")]
pub mod windows;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WindowInfo {
    pub id: u64,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub monitor_top: i32,
    pub is_maximized: bool,
    pub is_fullscreen: bool,
}

#[allow(dead_code)]
#[derive(Debug, Clone, Copy)]
pub enum OverlayEvent {
    MouseMove {
        local_x: i32,
        local_y: i32,
        global_x: i32,
        global_y: i32,
    },
    LeftDown {
        local_x: i32,
        local_y: i32,
        global_x: i32,
        global_y: i32,
    },
    LeftUp {
        local_x: i32,
        local_y: i32,
        global_x: i32,
        global_y: i32,
    },
    RightDown {
        local_x: i32,
        local_y: i32,
    },
    Quit,
}

pub trait PlatformOverlay {
    fn active_window(&mut self) -> Option<WindowInfo>;
    fn window_by_id(&mut self, id: u64) -> Option<WindowInfo>;
    fn window_at_point(&mut self, global_x: i32, global_y: i32) -> Option<WindowInfo>;
    fn focus_window(&mut self, id: u64);
    /// Registers the currently tracked window and overlay offset (overlay_pos = win_pos + offset)
    /// so OS move events (`EVENT_OBJECT_LOCATIONCHANGE` / `ConfigureNotify`) snap the overlay immediately.
    fn set_tracked_window(&mut self, id: Option<u64>, offset_x: i32, offset_y: i32);
    fn set_geometry(&mut self, x: i32, y: i32, width: u32, height: u32);
    fn set_visible(&mut self, visible: bool);
    fn set_interactive_rects(&mut self, rects: &[Rect]);
    fn present(&mut self, fb: &FrameBuffer);
    fn poll_events(&mut self) -> Vec<OverlayEvent>;
    /// Sleeps efficiently until OS events arrive (moving the overlay immediately if the tracked
    /// window moved) or `max_wait` elapses.
    fn wait_for_events(&mut self, max_wait: std::time::Duration);
    fn attach_tray_sender(&mut self, _tx: Sender<MenuAction>) {}
    fn sync_tray_config(&mut self, _cfg: &AppConfig) {}
    fn handles_native_tray(&self) -> bool {
        false
    }
}

pub fn create_overlay() -> Result<Box<dyn PlatformOverlay>, String> {
    #[cfg(target_os = "linux")]
    {
        let is_wayland = std::env::var("XDG_SESSION_TYPE")
            .map(|v| v.eq_ignore_ascii_case("wayland"))
            .unwrap_or(false)
            || std::env::var_os("WAYLAND_DISPLAY").is_some();

        if is_wayland {
            // 1. Try wlr-layer-shell + compositor tracker (Hyprland, Sway, KDE Plasma Wayland)
            if let Some(tracker) = linux_window_trackers::detect_tracker() {
                match linux_layer_shell::LayerShellOverlay::new(tracker) {
                    Ok(ov) => return Ok(Box::new(ov)),
                    Err(err) => {
                        eprintln!("SnowCat: wlr-layer-shell unavailable ({err}), trying fallback...");
                    }
                }
            }

            // 2. Try GNOME Shell extension bridge (retry briefly on login/autostart race)
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
            let mut last_err;
            loop {
                match linux_gnome_wayland::GnomeWaylandOverlay::connect() {
                    Ok(ov) => return Ok(Box::new(ov)),
                    Err(wl_err) => {
                        last_err = wl_err;
                        if std::time::Instant::now() >= deadline {
                            break;
                        }
                        std::thread::sleep(std::time::Duration::from_millis(250));
                    }
                }
            }

            // 3. Fallback to X11/XWayland if available
            if let Ok(x11) = linux_x11::X11Overlay::new() {
                eprintln!(
                    "SnowCat: Wayland backend unavailable, falling back to XWayland. ({last_err})"
                );
                return Ok(Box::new(x11));
            }
            return Err(format!(
                "{last_err}\nFor GNOME Wayland, install the extension: ./installer/install-gnome-extension.sh\nFor KDE Plasma Wayland, install the KWin script: ./installer/install-kwin-script.sh"
            ));
        }
        Ok(Box::new(linux_x11::X11Overlay::new()?))
    }
    #[cfg(target_os = "windows")]
    {
        Ok(Box::new(windows::Win32Overlay::new()?))
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        Err("Unsupported operating system (only Windows and Linux are supported).".to_string())
    }
}
