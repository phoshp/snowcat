use crate::platform::WindowInfo;
use serde::Deserialize;
use serde_json::Value;
use std::collections::HashMap;
use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const MIN_WINDOW_WIDTH: i32 = 320;
const MIN_WINDOW_HEIGHT: i32 = 200;
const CACHE_TTL: Duration = Duration::from_millis(25);

pub trait WaylandWindowTracker {
    fn active_window(&mut self) -> Option<WindowInfo>;
    fn window_by_id(&mut self, id: u64) -> Option<WindowInfo>;
    fn window_at_point(&mut self, global_x: i32, global_y: i32) -> Option<WindowInfo>;
    fn focus_window(&mut self, id: u64);
}

pub fn detect_tracker() -> Option<Box<dyn WaylandWindowTracker>> {
    if let Ok(tracker) = HyprlandTracker::new() {
        return Some(Box::new(tracker));
    }
    if let Ok(tracker) = SwayTracker::new() {
        return Some(Box::new(tracker));
    }
    if is_kde_desktop() {
        if let Ok(tracker) = KWinTracker::new() {
            return Some(Box::new(tracker));
        }
    }
    None
}

fn is_kde_desktop() -> bool {
    std::env::var("XDG_CURRENT_DESKTOP")
        .map(|v| v.to_ascii_lowercase().contains("kde"))
        .unwrap_or(false)
        || std::env::var("DESKTOP_SESSION")
            .map(|v| v.to_ascii_lowercase().contains("plasma"))
            .unwrap_or(false)
}

// ============================================================================
// Hyprland IPC Tracker
// ============================================================================

pub struct HyprlandTracker {
    socket_path: PathBuf,
    last_refresh: Instant,
    active: Option<WindowInfo>,
    windows: Vec<WindowInfo>,
}

impl HyprlandTracker {
    pub fn new() -> Result<Self, String> {
        let sig = std::env::var("HYPRLAND_INSTANCE_SIGNATURE")
            .map_err(|_| "HYPRLAND_INSTANCE_SIGNATURE is not set".to_string())?;
        if sig.is_empty() {
            return Err("HYPRLAND_INSTANCE_SIGNATURE is empty".to_string());
        }

        let mut candidates = Vec::new();
        if let Ok(runtime_dir) = std::env::var("XDG_RUNTIME_DIR") {
            if !runtime_dir.is_empty() {
                candidates.push(PathBuf::from(runtime_dir).join("hypr").join(&sig).join(".socket.sock"));
            }
        }
        candidates.push(PathBuf::from("/tmp/hypr").join(&sig).join(".socket.sock"));

        let socket_path = candidates
            .into_iter()
            .find(|p| p.exists())
            .ok_or_else(|| "Hyprland IPC socket not found".to_string())?;

        // Verify connectivity
        let tracker = Self {
            socket_path,
            last_refresh: Instant::now() - Duration::from_secs(10),
            active: None,
            windows: Vec::new(),
        };
        let _ = tracker.query("j/monitors")?;
        Ok(tracker)
    }

    fn query(&self, cmd: &str) -> Result<String, String> {
        let mut stream = UnixStream::connect(&self.socket_path)
            .map_err(|e| format!("Failed to connect to Hyprland IPC: {e}"))?;
        let _ = stream.set_read_timeout(Some(Duration::from_millis(200)));
        let _ = stream.set_write_timeout(Some(Duration::from_millis(200)));
        stream
            .write_all(cmd.as_bytes())
            .map_err(|e| format!("Failed to write Hyprland IPC command: {e}"))?;
        let mut out = String::new();
        stream
            .read_to_string(&mut out)
            .map_err(|e| format!("Failed to read Hyprland IPC response: {e}"))?;
        Ok(out)
    }

    fn refresh_if_needed(&mut self) {
        if self.last_refresh.elapsed() < CACHE_TTL {
            return;
        }
        self.last_refresh = Instant::now();

        let mut monitor_tops: HashMap<i64, i32> = HashMap::new();
        let mut active_workspaces: Vec<i64> = Vec::new();
        if let Ok(mon_raw) = self.query("j/monitors") {
            if let Ok(Value::Array(mons)) = serde_json::from_str::<Value>(&mon_raw) {
                for m in mons {
                    let id = m.get("id").and_then(|v| v.as_i64()).unwrap_or(0);
                    let y = m.get("y").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
                    monitor_tops.insert(id, y);
                    if let Some(ws_id) = m
                        .get("activeWorkspace")
                        .and_then(|ws| ws.get("id"))
                        .and_then(|v| v.as_i64())
                    {
                        active_workspaces.push(ws_id);
                    }
                }
            }
        }

        self.active = self
            .query("j/activewindow")
            .ok()
            .and_then(|raw| serde_json::from_str::<Value>(&raw).ok())
            .and_then(|v| parse_hypr_client(&v, &monitor_tops));

        let mut list = Vec::new();
        if let Ok(clients_raw) = self.query("j/clients") {
            if let Ok(Value::Array(clients)) = serde_json::from_str::<Value>(&clients_raw) {
                for c in clients {
                    let ws_id = c
                        .get("workspace")
                        .and_then(|ws| ws.get("id"))
                        .and_then(|v| v.as_i64())
                        .unwrap_or(-1);
                    if !active_workspaces.is_empty() && !active_workspaces.contains(&ws_id) {
                        continue;
                    }
                    if let Some(info) = parse_hypr_client(&c, &monitor_tops) {
                        list.push(info);
                    }
                }
            }
        }
        self.windows = list;
    }
}

fn parse_hypr_address(val: &Value) -> Option<u64> {
    let s = val.as_str()?;
    let trimmed = s.strip_prefix("0x").unwrap_or(s);
    u64::from_str_radix(trimmed, 16).ok()
}

fn parse_hypr_client(v: &Value, monitor_tops: &HashMap<i64, i32>) -> Option<WindowInfo> {
    let id = parse_hypr_address(v.get("address")?)?;
    if id == 0 {
        return None;
    }
    if v.get("mapped").and_then(|b| b.as_bool()) == Some(false) {
        return None;
    }
    if v.get("hidden").and_then(|b| b.as_bool()) == Some(true) {
        return None;
    }
    let at = v.get("at")?.as_array()?;
    let size = v.get("size")?.as_array()?;
    if at.len() < 2 || size.len() < 2 {
        return None;
    }
    let x = at[0].as_i64()? as i32;
    let y = at[1].as_i64()? as i32;
    let width = size[0].as_i64()? as i32;
    let height = size[1].as_i64()? as i32;
    if width < MIN_WINDOW_WIDTH || height < MIN_WINDOW_HEIGHT {
        return None;
    }

    let mon_id = v.get("monitor").and_then(|m| m.as_i64()).unwrap_or(0);
    let monitor_top = monitor_tops.get(&mon_id).copied().unwrap_or(0);

    let (is_maximized, is_fullscreen) = match v.get("fullscreen") {
        Some(Value::Bool(b)) => (false, *b),
        Some(Value::Number(n)) => {
            let mode = n.as_i64().unwrap_or(0);
            (mode == 1, mode >= 2)
        }
        _ => (false, false),
    };

    Some(WindowInfo {
        id,
        x,
        y,
        width,
        height,
        monitor_top,
        is_maximized,
        is_fullscreen,
    })
}

impl WaylandWindowTracker for HyprlandTracker {
    fn active_window(&mut self) -> Option<WindowInfo> {
        self.refresh_if_needed();
        self.active
    }

    fn window_by_id(&mut self, id: u64) -> Option<WindowInfo> {
        self.refresh_if_needed();
        if let Some(a) = self.active {
            if a.id == id {
                return Some(a);
            }
        }
        self.windows.iter().copied().find(|w| w.id == id)
    }

    fn window_at_point(&mut self, global_x: i32, global_y: i32) -> Option<WindowInfo> {
        self.refresh_if_needed();
        self.windows.iter().rev().copied().find(|info| {
            global_x >= info.x
                && global_x < info.x + info.width
                && global_y >= info.y
                && global_y < info.y + info.height
        })
    }

    fn focus_window(&mut self, id: u64) {
        let _ = self.query(&format!("dispatch focuswindow address:0x{id:x}"));
    }
}

// ============================================================================
// Sway IPC Tracker
// ============================================================================

const SWAY_IPC_MAGIC: &[u8; 6] = b"i3-ipc";
const SWAY_IPC_RUN_COMMAND: u32 = 0;
const SWAY_IPC_GET_TREE: u32 = 4;

pub struct SwayTracker {
    socket_path: PathBuf,
    last_refresh: Instant,
    active: Option<WindowInfo>,
    windows: Vec<WindowInfo>,
}

impl SwayTracker {
    pub fn new() -> Result<Self, String> {
        let sock = std::env::var("SWAYSOCK")
            .or_else(|_| std::env::var("I3SOCK"))
            .map_err(|_| "SWAYSOCK is not set".to_string())?;
        let socket_path = PathBuf::from(sock);
        if !socket_path.exists() {
            return Err("Sway IPC socket does not exist".to_string());
        }
        let tracker = Self {
            socket_path,
            last_refresh: Instant::now() - Duration::from_secs(10),
            active: None,
            windows: Vec::new(),
        };
        let _ = tracker.ipc_request(SWAY_IPC_GET_TREE, "")?;
        Ok(tracker)
    }

    fn ipc_request(&self, msg_type: u32, payload: &str) -> Result<String, String> {
        let mut stream = UnixStream::connect(&self.socket_path)
            .map_err(|e| format!("Failed to connect to Sway IPC: {e}"))?;
        let _ = stream.set_read_timeout(Some(Duration::from_millis(200)));
        let _ = stream.set_write_timeout(Some(Duration::from_millis(200)));

        let bytes = payload.as_bytes();
        let mut req = Vec::with_capacity(14 + bytes.len());
        req.extend_from_slice(SWAY_IPC_MAGIC);
        req.extend_from_slice(&(bytes.len() as u32).to_ne_bytes());
        req.extend_from_slice(&msg_type.to_ne_bytes());
        req.extend_from_slice(bytes);

        stream
            .write_all(&req)
            .map_err(|e| format!("Failed to write Sway IPC request: {e}"))?;

        let mut header = [0u8; 14];
        stream
            .read_exact(&mut header)
            .map_err(|e| format!("Failed to read Sway IPC header: {e}"))?;
        if &header[0..6] != SWAY_IPC_MAGIC {
            return Err("Invalid Sway IPC magic header".to_string());
        }
        let resp_len = u32::from_ne_bytes([header[6], header[7], header[8], header[9]]) as usize;
        let mut body = vec![0u8; resp_len];
        stream
            .read_exact(&mut body)
            .map_err(|e| format!("Failed to read Sway IPC body: {e}"))?;
        String::from_utf8(body).map_err(|e| format!("Invalid UTF-8 from Sway IPC: {e}"))
    }

    fn refresh_if_needed(&mut self) {
        if self.last_refresh.elapsed() < CACHE_TTL {
            return;
        }
        self.last_refresh = Instant::now();

        let Ok(raw) = self.ipc_request(SWAY_IPC_GET_TREE, "") else {
            return;
        };
        let Ok(root) = serde_json::from_str::<Value>(&raw) else {
            return;
        };

        let mut active = None;
        let mut windows = Vec::new();
        collect_sway_windows(&root, 0, &mut active, &mut windows);
        self.active = active;
        self.windows = windows;
    }
}

fn collect_sway_windows(
    node: &Value,
    monitor_top: i32,
    active: &mut Option<WindowInfo>,
    windows: &mut Vec<WindowInfo>,
) {
    let node_type = node.get("type").and_then(|v| v.as_str()).unwrap_or("");
    let next_monitor_top = if node_type == "output" {
        node.get("rect")
            .and_then(|r| r.get("y"))
            .and_then(|v| v.as_i64())
            .map(|y| y as i32)
            .unwrap_or(monitor_top)
    } else {
        monitor_top
    };

    let has_pid = node.get("pid").and_then(|v| v.as_i64()).is_some();
    let is_visible = node
        .get("visible")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);

    if has_pid && is_visible && (node_type == "con" || node_type == "floating_con") {
        if let (Some(id), Some(rect)) = (
            node.get("id").and_then(|v| v.as_u64()),
            node.get("rect"),
        ) {
            let x = rect.get("x").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
            let y = rect.get("y").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
            let width = rect.get("width").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
            let height = rect.get("height").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
            if width >= MIN_WINDOW_WIDTH && height >= MIN_WINDOW_HEIGHT {
                let is_fullscreen = node
                    .get("fullscreen_mode")
                    .and_then(|v| v.as_i64())
                    .unwrap_or(0)
                    != 0;
                let info = WindowInfo {
                    id,
                    x,
                    y,
                    width,
                    height,
                    monitor_top: next_monitor_top,
                    is_maximized: false,
                    is_fullscreen,
                };
                if node.get("focused").and_then(|v| v.as_bool()) == Some(true) {
                    *active = Some(info);
                }
                windows.push(info);
            }
        }
    }

    if let Some(children) = node.get("nodes").and_then(|v| v.as_array()) {
        for child in children {
            collect_sway_windows(child, next_monitor_top, active, windows);
        }
    }
    if let Some(floating) = node.get("floating_nodes").and_then(|v| v.as_array()) {
        for child in floating {
            collect_sway_windows(child, next_monitor_top, active, windows);
        }
    }
}

impl WaylandWindowTracker for SwayTracker {
    fn active_window(&mut self) -> Option<WindowInfo> {
        self.refresh_if_needed();
        self.active
    }

    fn window_by_id(&mut self, id: u64) -> Option<WindowInfo> {
        self.refresh_if_needed();
        self.windows.iter().copied().find(|w| w.id == id)
    }

    fn window_at_point(&mut self, global_x: i32, global_y: i32) -> Option<WindowInfo> {
        self.refresh_if_needed();
        self.windows.iter().rev().copied().find(|info| {
            global_x >= info.x
                && global_x < info.x + info.width
                && global_y >= info.y
                && global_y < info.y + info.height
        })
    }

    fn focus_window(&mut self, id: u64) {
        let _ = self.ipc_request(SWAY_IPC_RUN_COMMAND, &format!("[con_id={id}] focus"));
    }
}

// ============================================================================
// KDE Plasma KWin D-Bus Bridge Tracker
// ============================================================================

#[derive(Default)]
struct KWinSharedState {
    active_id: Option<u64>,
    windows: Vec<WindowInfo>,
    pending_focus: Option<u64>,
}

#[derive(Deserialize)]
struct KWinWindowEntry {
    id: u64,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    monitor_top: i32,
    maximized: bool,
    fullscreen: bool,
}

#[derive(Deserialize)]
struct KWinSnapshot {
    active: Option<u64>,
    windows: Vec<KWinWindowEntry>,
}

struct KWinBridgeService {
    state: Arc<Mutex<KWinSharedState>>,
}

#[zbus::interface(name = "dev.snowcat.KWinBridge")]
impl KWinBridgeService {
    fn update_windows(&self, json: &str) {
        if let Ok(snap) = serde_json::from_str::<KWinSnapshot>(json) {
            if let Ok(mut guard) = self.state.lock() {
                guard.active_id = snap.active;
                guard.windows = snap
                    .windows
                    .into_iter()
                    .filter(|w| w.w >= MIN_WINDOW_WIDTH && w.h >= MIN_WINDOW_HEIGHT)
                    .map(|w| WindowInfo {
                        id: w.id,
                        x: w.x,
                        y: w.y,
                        width: w.w,
                        height: w.h,
                        monitor_top: w.monitor_top,
                        is_maximized: w.maximized,
                        is_fullscreen: w.fullscreen,
                    })
                    .collect();
            }
        }
    }

    fn poll_focus_request(&self) -> u64 {
        if let Ok(mut guard) = self.state.lock() {
            return guard.pending_focus.take().unwrap_or(0);
        }
        0
    }
}

pub struct KWinTracker {
    state: Arc<Mutex<KWinSharedState>>,
    _conn: zbus::blocking::Connection,
}

impl KWinTracker {
    pub fn new() -> Result<Self, String> {
        let state = Arc::new(Mutex::new(KWinSharedState::default()));
        let service = KWinBridgeService {
            state: Arc::clone(&state),
        };
        let conn = zbus::blocking::connection::Builder::session()
            .map_err(|e| format!("Failed to create D-Bus session builder: {e}"))?
            .name("dev.snowcat.KWinBridge")
            .map_err(|e| format!("Failed to request D-Bus name dev.snowcat.KWinBridge: {e}"))?
            .serve_at("/dev/snowcat/KWinBridge", service)
            .map_err(|e| format!("Failed to serve KWin D-Bus bridge: {e}"))?
            .build()
            .map_err(|e| format!("Failed to start KWin D-Bus bridge: {e}"))?;

        Ok(Self { state, _conn: conn })
    }
}

impl WaylandWindowTracker for KWinTracker {
    fn active_window(&mut self) -> Option<WindowInfo> {
        let guard = self.state.lock().ok()?;
        let active_id = guard.active_id?;
        guard.windows.iter().copied().find(|w| w.id == active_id)
    }

    fn window_by_id(&mut self, id: u64) -> Option<WindowInfo> {
        let guard = self.state.lock().ok()?;
        guard.windows.iter().copied().find(|w| w.id == id)
    }

    fn window_at_point(&mut self, global_x: i32, global_y: i32) -> Option<WindowInfo> {
        let guard = self.state.lock().ok()?;
        guard.windows.iter().rev().copied().find(|info| {
            global_x >= info.x
                && global_x < info.x + info.width
                && global_y >= info.y
                && global_y < info.y + info.height
        })
    }

    fn focus_window(&mut self, id: u64) {
        if let Ok(mut guard) = self.state.lock() {
            guard.pending_focus = Some(id);
        }
    }
}
