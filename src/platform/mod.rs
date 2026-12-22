use crate::menu::Rect;
use crate::renderer::FrameBuffer;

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
}

pub fn create_overlay() -> Result<Box<dyn PlatformOverlay>, String> {
    #[cfg(target_os = "linux")]
    {
        Ok(Box::new(linux_x11::X11Overlay::new()?))
    }
    #[cfg(target_os = "windows")]
    {
        Ok(Box::new(windows::Win32Overlay::new()?))
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        Err("Desteklenmeyen isletim sistemi (sadece Windows ve Linux X11 desteklenir).".to_string())
    }
}
