use crate::config::{AppConfig, CatPalette};
use crate::menu::{MenuAction, Rect};
use crate::platform::{OverlayEvent, PlatformOverlay, WindowInfo};
use crate::renderer::FrameBuffer;
use crate::sprites::{app_icon, recolor_pixel};
use std::ffi::c_void;
use std::fs::{File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::fd::AsRawFd;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::ptr;
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};

const MSG_SET_GEOMETRY: u8 = 0x01;
const MSG_SET_VISIBLE: u8 = 0x02;
const MSG_SET_RECTS: u8 = 0x03;
const MSG_FRAME: u8 = 0x04;
const MSG_FOCUS_WINDOW: u8 = 0x05;
const MSG_SET_TRACKED: u8 = 0x06;
const MSG_TRAY_SYNC: u8 = 0x07;
const MSG_TRAY_ICON: u8 = 0x08;
const MSG_FRAME_SHM: u8 = 0x09;

const EVT_WINDOWS: u8 = 0x10;
const EVT_MOUSE: u8 = 0x11;
const EVT_MENU_ACTION: u8 = 0x12;

const PROT_READ: i32 = 1;
const PROT_WRITE: i32 = 2;
const MAP_SHARED: i32 = 1;

#[repr(C)]
struct PollFd {
    fd: i32,
    events: i16,
    revents: i16,
}
const POLLIN: i16 = 0x0001;

extern "C" {
    fn poll(fds: *mut PollFd, nfds: usize, timeout: i32) -> i32;
    fn getuid() -> u32;
    fn mmap(
        addr: *mut c_void,
        length: usize,
        prot: i32,
        flags: i32,
        fd: i32,
        offset: isize,
    ) -> *mut c_void;
    fn munmap(addr: *mut c_void, length: usize) -> i32;
}

pub fn socket_path() -> PathBuf {
    if let Ok(dir) = std::env::var("XDG_RUNTIME_DIR") {
        if !dir.is_empty() {
            return PathBuf::from(dir).join("snowcat.sock");
        }
    }
    let uid = unsafe { getuid() };
    PathBuf::from(format!("/tmp/snowcat-{uid}.sock"))
}

fn shm_path() -> PathBuf {
    if let Ok(dir) = std::env::var("XDG_RUNTIME_DIR") {
        if !dir.is_empty() {
            return PathBuf::from(dir).join("snowcat-fb.shm");
        }
    }
    let uid = unsafe { getuid() };
    PathBuf::from(format!("/tmp/snowcat-fb-{uid}.shm"))
}

struct ShmFrameBuffer {
    path: PathBuf,
    file: File,
    ptr: *mut u8,
    mapped_len: usize,
    slot_stride: usize,
    slot: usize,
}

impl ShmFrameBuffer {
    fn ensure_capacity(&mut self, frame_bytes: usize) -> Result<(), String> {
        let needed_slot = ((frame_bytes + 65535) / 65536).max(1) * 65536;
        let needed_total = needed_slot * 2;
        if needed_total <= self.mapped_len && !self.ptr.is_null() {
            return Ok(());
        }
        if !self.ptr.is_null() && self.mapped_len > 0 {
            unsafe {
                munmap(self.ptr as *mut c_void, self.mapped_len);
            }
            self.ptr = ptr::null_mut();
            self.mapped_len = 0;
        }
        self.file
            .set_len(needed_total as u64)
            .map_err(|e| format!("Failed to resize SHM file: {e}"))?;
        let raw = unsafe {
            mmap(
                ptr::null_mut(),
                needed_total,
                PROT_READ | PROT_WRITE,
                MAP_SHARED,
                self.file.as_raw_fd(),
                0,
            )
        };
        if raw == (-1isize as *mut c_void) || raw.is_null() {
            return Err("mmap failed for GNOME SHM framebuffer".to_string());
        }
        self.ptr = raw as *mut u8;
        self.mapped_len = needed_total;
        self.slot_stride = needed_slot;
        self.slot = 0;
        Ok(())
    }

    fn new(initial_frame_bytes: usize) -> Result<Self, String> {
        let path = shm_path();
        let file = OpenOptions::new()
            .create(true)
            .read(true)
            .write(true)
            .open(&path)
            .map_err(|e| format!("Failed to open SHM file {}: {e}", path.display()))?;
        let mut shm = Self {
            path,
            file,
            ptr: ptr::null_mut(),
            mapped_len: 0,
            slot_stride: 0,
            slot: 0,
        };
        shm.ensure_capacity(initial_frame_bytes)?;
        Ok(shm)
    }

    fn write(&mut self, data: &[u8]) -> Result<(usize, usize), String> {
        self.ensure_capacity(data.len())?;
        let offset = self.slot * self.slot_stride;
        self.slot ^= 1;
        unsafe {
            ptr::copy_nonoverlapping(data.as_ptr(), self.ptr.add(offset), data.len());
        }
        Ok((offset, self.mapped_len))
    }
}

impl Drop for ShmFrameBuffer {
    fn drop(&mut self) {
        if !self.ptr.is_null() && self.mapped_len > 0 {
            unsafe {
                munmap(self.ptr as *mut c_void, self.mapped_len);
            }
        }
        let _ = std::fs::remove_file(&self.path);
    }
}

pub struct GnomeWaylandOverlay {
    stream: UnixStream,
    read_buf: Vec<u8>,
    send_buf: Vec<u8>,
    shm: Option<ShmFrameBuffer>,
    active_win_id: Option<u64>,
    windows: Vec<WindowInfo>,
    pending_events: Vec<OverlayEvent>,
    tray_tx: Option<Sender<MenuAction>>,
    last_geom: Option<(i32, i32, u32, u32)>,
    last_visible: Option<bool>,
    last_rects: Vec<Rect>,
    last_tracked: (Option<u64>, i32, i32),
    last_icon_palette: Option<CatPalette>,
    windows_dirty: bool,
    disconnected: bool,
}

impl GnomeWaylandOverlay {
    pub fn connect() -> Result<Self, String> {
        let path = socket_path();
        let stream = UnixStream::connect(&path).map_err(|e| {
            format!(
                "Failed to connect to GNOME Shell extension ({}): {e}",
                path.display()
            )
        })?;
        stream
            .set_nonblocking(true)
            .map_err(|e| format!("set_nonblocking failed: {e}"))?;

        Ok(Self {
            stream,
            read_buf: Vec::with_capacity(64 * 1024),
            send_buf: Vec::with_capacity(4096),
            shm: ShmFrameBuffer::new(256 * 1024).ok(),
            active_win_id: None,
            windows: Vec::new(),
            pending_events: Vec::new(),
            tray_tx: None,
            last_geom: None,
            last_visible: None,
            last_rects: Vec::new(),
            last_tracked: (None, 0, 0),
            last_icon_palette: None,
            windows_dirty: false,
            disconnected: false,
        })
    }

    fn send_msg(&mut self, msg_type: u8, payload: &[u8]) {
        if self.disconnected {
            return;
        }
        let len = payload.len() as u32;
        self.send_buf.clear();
        self.send_buf.reserve(5 + payload.len());
        self.send_buf.push(msg_type);
        self.send_buf.extend_from_slice(&len.to_le_bytes());
        self.send_buf.extend_from_slice(payload);

        let mut offset = 0;
        while offset < self.send_buf.len() {
            match self.stream.write(&self.send_buf[offset..]) {
                Ok(0) => {
                    self.disconnected = true;
                    self.pending_events.push(OverlayEvent::Quit);
                    return;
                }
                Ok(n) => offset += n,
                Err(ref e) if e.kind() == io::ErrorKind::WouldBlock => {
                    std::thread::sleep(Duration::from_millis(1));
                }
                Err(_) => {
                    self.disconnected = true;
                    self.pending_events.push(OverlayEvent::Quit);
                    return;
                }
            }
        }
    }

    fn send_tray_icon(&mut self, palette: CatPalette) {
        let icon = app_icon();
        let w = icon.width as u32;
        let h = icon.height as u32;
        let mut payload = Vec::with_capacity(8 + (w as usize) * (h as usize) * 4);
        payload.extend_from_slice(&w.to_le_bytes());
        payload.extend_from_slice(&h.to_le_bytes());
        for y in 0..icon.height {
            for x in 0..icon.width {
                let c = recolor_pixel(icon.pixels[y * icon.width + x], palette, x, y);
                let a = c.3 as u32;
                let r = (c.0 as u32 * a + 127) / 255;
                let g = (c.1 as u32 * a + 127) / 255;
                let b = (c.2 as u32 * a + 127) / 255;
                // Premultiplied BGRA
                payload.push(b as u8);
                payload.push(g as u8);
                payload.push(r as u8);
                payload.push(c.3);
            }
        }
        self.send_msg(MSG_TRAY_ICON, &payload);
        self.last_icon_palette = Some(palette);
    }

    fn drain_socket(&mut self) {
        if self.disconnected {
            return;
        }
        let mut tmp = [0u8; 8192];
        loop {
            match self.stream.read(&mut tmp) {
                Ok(0) => {
                    self.disconnected = true;
                    self.pending_events.push(OverlayEvent::Quit);
                    break;
                }
                Ok(n) => self.read_buf.extend_from_slice(&tmp[..n]),
                Err(ref e) if e.kind() == io::ErrorKind::WouldBlock => break,
                Err(_) => {
                    self.disconnected = true;
                    self.pending_events.push(OverlayEvent::Quit);
                    break;
                }
            }
        }

        loop {
            if self.read_buf.len() < 5 {
                break;
            }
            let msg_type = self.read_buf[0];
            let len = u32::from_le_bytes([
                self.read_buf[1],
                self.read_buf[2],
                self.read_buf[3],
                self.read_buf[4],
            ]) as usize;
            if self.read_buf.len() < 5 + len {
                break;
            }
            let payload: Vec<u8> = self.read_buf.drain(..5 + len).skip(5).collect();
            self.handle_event(msg_type, &payload);
        }
    }

    fn handle_event(&mut self, msg_type: u8, payload: &[u8]) {
        match msg_type {
            EVT_WINDOWS => {
                if payload.len() < 13 {
                    return;
                }
                let has_active = payload[0] != 0;
                let active_id = u64::from_le_bytes(payload[1..9].try_into().unwrap());
                let count = u32::from_le_bytes(payload[9..13].try_into().unwrap()) as usize;
                let mut windows = Vec::with_capacity(count);
                let mut off = 13;
                for _ in 0..count {
                    if off + 29 > payload.len() {
                        break;
                    }
                    let id = u64::from_le_bytes(payload[off..off + 8].try_into().unwrap());
                    let x = i32::from_le_bytes(payload[off + 8..off + 12].try_into().unwrap());
                    let y = i32::from_le_bytes(payload[off + 12..off + 16].try_into().unwrap());
                    let w = i32::from_le_bytes(payload[off + 16..off + 20].try_into().unwrap());
                    let h = i32::from_le_bytes(payload[off + 20..off + 24].try_into().unwrap());
                    let monitor_top =
                        i32::from_le_bytes(payload[off + 24..off + 28].try_into().unwrap());
                    let flags = payload[off + 28];
                    windows.push(WindowInfo {
                        id,
                        x,
                        y,
                        width: w,
                        height: h,
                        monitor_top,
                        is_maximized: (flags & 1) != 0,
                        is_fullscreen: (flags & 2) != 0,
                    });
                    off += 29;
                }
                self.active_win_id = if has_active { Some(active_id) } else { None };
                self.windows = windows;
                self.windows_dirty = true;
            }
            EVT_MOUSE => {
                if payload.len() < 17 {
                    return;
                }
                let kind = payload[0];
                let local_x = i32::from_le_bytes([payload[1], payload[2], payload[3], payload[4]]);
                let local_y = i32::from_le_bytes([payload[5], payload[6], payload[7], payload[8]]);
                let global_x =
                    i32::from_le_bytes([payload[9], payload[10], payload[11], payload[12]]);
                let global_y =
                    i32::from_le_bytes([payload[13], payload[14], payload[15], payload[16]]);
                let ev = match kind {
                    0 => OverlayEvent::MouseMove {
                        local_x,
                        local_y,
                        global_x,
                        global_y,
                    },
                    1 => OverlayEvent::LeftDown {
                        local_x,
                        local_y,
                        global_x,
                        global_y,
                    },
                    2 => OverlayEvent::LeftUp {
                        local_x,
                        local_y,
                        global_x,
                        global_y,
                    },
                    3 => OverlayEvent::RightDown { local_x, local_y },
                    _ => return,
                };
                self.pending_events.push(ev);
            }
            EVT_MENU_ACTION => {
                if let Ok(action_str) = std::str::from_utf8(payload) {
                    let action = match action_str {
                        "set_palette:orange_tabby" => {
                            Some(MenuAction::SetPalette(CatPalette::OrangeTabby))
                        }
                        "set_palette:black" => Some(MenuAction::SetPalette(CatPalette::Black)),
                        "set_palette:white" => Some(MenuAction::SetPalette(CatPalette::White)),
                        "set_palette:tuxedo" => Some(MenuAction::SetPalette(CatPalette::Tuxedo)),
                        "clear_snow" => Some(MenuAction::ClearSnowNow),
                        "toggle_pause" => Some(MenuAction::TogglePause),
                        "toggle_autostart" => Some(MenuAction::ToggleAutostart),
                        "quit" => Some(MenuAction::Quit),
                        _ => None,
                    };
                    if let (Some(a), Some(tx)) = (action, &self.tray_tx) {
                        let _ = tx.send(a);
                    }
                }
            }
            _ => {}
        }
    }
}

impl PlatformOverlay for GnomeWaylandOverlay {
    fn active_window(&mut self) -> Option<WindowInfo> {
        let active_id = self.active_win_id?;
        self.windows.iter().copied().find(|w| w.id == active_id)
    }

    fn window_by_id(&mut self, id: u64) -> Option<WindowInfo> {
        self.windows.iter().copied().find(|w| w.id == id)
    }

    fn window_at_point(&mut self, global_x: i32, global_y: i32) -> Option<WindowInfo> {
        self.windows.iter().rev().copied().find(|info| {
            global_x >= info.x
                && global_x < info.x + info.width
                && global_y >= info.y
                && global_y < info.y + info.height
        })
    }

    fn focus_window(&mut self, id: u64) {
        self.send_msg(MSG_FOCUS_WINDOW, &id.to_le_bytes());
    }

    fn set_tracked_window(&mut self, id: Option<u64>, offset_x: i32, offset_y: i32) {
        let next = (id, offset_x, offset_y);
        if self.last_tracked == next {
            return;
        }
        self.last_tracked = next;
        let mut payload = Vec::with_capacity(17);
        if let Some(win_id) = id {
            payload.push(1);
            payload.extend_from_slice(&win_id.to_le_bytes());
        } else {
            payload.push(0);
            payload.extend_from_slice(&0u64.to_le_bytes());
        }
        payload.extend_from_slice(&offset_x.to_le_bytes());
        payload.extend_from_slice(&offset_y.to_le_bytes());
        self.send_msg(MSG_SET_TRACKED, &payload);
    }

    fn set_geometry(&mut self, x: i32, y: i32, width: u32, height: u32) {
        let width = width.max(1);
        let height = height.max(1);
        let next = (x, y, width, height);
        if self.last_geom == Some(next) {
            return;
        }
        self.last_geom = Some(next);
        let mut payload = Vec::with_capacity(16);
        payload.extend_from_slice(&x.to_le_bytes());
        payload.extend_from_slice(&y.to_le_bytes());
        payload.extend_from_slice(&width.to_le_bytes());
        payload.extend_from_slice(&height.to_le_bytes());
        self.send_msg(MSG_SET_GEOMETRY, &payload);
    }

    fn set_visible(&mut self, visible: bool) {
        if self.last_visible == Some(visible) {
            return;
        }
        self.last_visible = Some(visible);
        self.send_msg(MSG_SET_VISIBLE, &[u8::from(visible)]);
    }

    fn set_interactive_rects(&mut self, rects: &[Rect]) {
        if self.last_rects == rects {
            return;
        }
        self.last_rects.clear();
        self.last_rects.extend_from_slice(rects);

        let count = rects.len() as u32;
        let mut payload = Vec::with_capacity(4 + rects.len() * 16);
        payload.extend_from_slice(&count.to_le_bytes());
        for r in rects {
            payload.extend_from_slice(&r.x.to_le_bytes());
            payload.extend_from_slice(&r.y.to_le_bytes());
            payload.extend_from_slice(&r.w.to_le_bytes());
            payload.extend_from_slice(&r.h.to_le_bytes());
        }
        self.send_msg(MSG_SET_RECTS, &payload);
    }

    fn present(&mut self, fb: &FrameBuffer) {
        if self.last_visible != Some(true) || fb.width == 0 || fb.height == 0 {
            return;
        }
        if let Some(shm) = &mut self.shm {
            if let Ok((offset, mapped_len)) = shm.write(&fb.data) {
                let mut payload = [0u8; 16];
                payload[0..4].copy_from_slice(&fb.width.to_le_bytes());
                payload[4..8].copy_from_slice(&fb.height.to_le_bytes());
                payload[8..12].copy_from_slice(&(mapped_len as u32).to_le_bytes());
                payload[12..16].copy_from_slice(&(offset as u32).to_le_bytes());
                self.send_msg(MSG_FRAME_SHM, &payload);
                return;
            }
        }
        let mut payload = Vec::with_capacity(8 + fb.data.len());
        payload.extend_from_slice(&fb.width.to_le_bytes());
        payload.extend_from_slice(&fb.height.to_le_bytes());
        payload.extend_from_slice(&fb.data);
        self.send_msg(MSG_FRAME, &payload);
    }

    fn poll_events(&mut self) -> Vec<OverlayEvent> {
        self.drain_socket();
        std::mem::take(&mut self.pending_events)
    }

    fn wait_for_events(&mut self, max_wait: Duration) {
        if self.disconnected {
            return;
        }
        let deadline = Instant::now() + max_wait;
        let fd = self.stream.as_raw_fd();
        loop {
            self.drain_socket();
            let now = Instant::now();
            if now >= deadline || !self.pending_events.is_empty() || self.windows_dirty {
                self.windows_dirty = false;
                break;
            }
            let remaining_ms = (deadline - now).as_millis().min(i32::MAX as u128) as i32;
            if remaining_ms <= 0 {
                break;
            }
            let mut pfd = PollFd {
                fd,
                events: POLLIN,
                revents: 0,
            };
            unsafe {
                poll(&mut pfd, 1, remaining_ms);
            }
        }
    }

    fn attach_tray_sender(&mut self, tx: Sender<MenuAction>) {
        self.tray_tx = Some(tx);
    }

    fn sync_tray_config(&mut self, cfg: &AppConfig) {
        let palette_id = match cfg.palette {
            CatPalette::OrangeTabby => "orange_tabby",
            CatPalette::Black => "black",
            CatPalette::White => "white",
            CatPalette::Tuxedo => "tuxedo",
        };
        let json = format!(
            "{{\"palette\":\"{palette_id}\",\"paused\":{},\"autostart\":{}}}",
            cfg.paused, cfg.autostart
        );
        self.send_msg(MSG_TRAY_SYNC, json.as_bytes());
        if self.last_icon_palette != Some(cfg.palette) {
            self.send_tray_icon(cfg.palette);
        }
    }

    fn handles_native_tray(&self) -> bool {
        true
    }
}
