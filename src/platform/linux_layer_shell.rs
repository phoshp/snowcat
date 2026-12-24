use crate::menu::Rect;
use crate::platform::linux_window_trackers::WaylandWindowTracker;
use crate::platform::{OverlayEvent, PlatformOverlay, WindowInfo};
use crate::renderer::FrameBuffer;
use std::ffi::c_void;
use std::fs::{File, OpenOptions};
use std::os::fd::{AsFd, AsRawFd};
use std::path::PathBuf;
use std::ptr;
use std::time::{Duration, Instant};
use wayland_client::protocol::{
    wl_buffer, wl_compositor, wl_output, wl_pointer, wl_region, wl_registry, wl_seat, wl_shm,
    wl_shm_pool, wl_surface,
};
use wayland_client::{Connection, Dispatch, EventQueue, QueueHandle, WEnum};
use wayland_protocols_wlr::layer_shell::v1::client::{zwlr_layer_shell_v1, zwlr_layer_surface_v1};

const BTN_LEFT: u32 = 0x110;
const BTN_RIGHT: u32 = 0x111;

const PROT_READ: i32 = 1;
const PROT_WRITE: i32 = 2;
const MAP_SHARED: i32 = 1;
const POLLIN: i16 = 0x0001;

#[repr(C)]
struct PollFd {
    fd: i32,
    events: i16,
    revents: i16,
}

extern "C" {
    fn mmap(
        addr: *mut c_void,
        length: usize,
        prot: i32,
        flags: i32,
        fd: i32,
        offset: isize,
    ) -> *mut c_void;
    fn munmap(addr: *mut c_void, length: usize) -> i32;
    fn poll(fds: *mut PollFd, nfds: usize, timeout: i32) -> i32;
    fn getpid() -> u32;
}

struct ShmBuffer {
    _file: File,
    ptr: *mut u8,
    size: usize,
    width: u32,
    height: u32,
    pool: wl_shm_pool::WlShmPool,
    buffer: wl_buffer::WlBuffer,
}

impl ShmBuffer {
    fn new(
        shm: &wl_shm::WlShm,
        qh: &QueueHandle<WaylandState>,
        width: u32,
        height: u32,
    ) -> Result<Self, String> {
        let w = width.max(1);
        let h = height.max(1);
        let stride = (w as usize) * 4;
        let size = stride * (h as usize);

        let dir = std::env::var("XDG_RUNTIME_DIR")
            .ok()
            .filter(|d| !d.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("/tmp"));
        let pid = unsafe { getpid() };
        let path = dir.join(format!("snowcat-wl-shm-{pid}-{w}x{h}"));

        let file = OpenOptions::new()
            .create(true)
            .truncate(true)
            .read(true)
            .write(true)
            .open(&path)
            .map_err(|e| format!("Failed to create SHM backing file: {e}"))?;
        let _ = std::fs::remove_file(&path);
        file.set_len(size as u64)
            .map_err(|e| format!("Failed to size SHM backing file: {e}"))?;

        let raw_ptr = unsafe {
            mmap(
                ptr::null_mut(),
                size,
                PROT_READ | PROT_WRITE,
                MAP_SHARED,
                file.as_raw_fd(),
                0,
            )
        };
        if raw_ptr == (-1isize as *mut c_void) || raw_ptr.is_null() {
            return Err("mmap failed for Wayland SHM buffer".to_string());
        }

        let pool = shm.create_pool(file.as_fd(), size as i32, qh, ());
        let buffer = pool.create_buffer(
            0,
            w as i32,
            h as i32,
            stride as i32,
            wl_shm::Format::Argb8888,
            qh,
            (),
        );

        Ok(Self {
            _file: file,
            ptr: raw_ptr as *mut u8,
            size,
            width: w,
            height: h,
            pool,
            buffer,
        })
    }

    fn write_pixels(&mut self, data: &[u8]) {
        let len = data.len().min(self.size);
        unsafe {
            ptr::copy_nonoverlapping(data.as_ptr(), self.ptr, len);
        }
    }
}

impl Drop for ShmBuffer {
    fn drop(&mut self) {
        self.buffer.destroy();
        self.pool.destroy();
        unsafe {
            munmap(self.ptr as *mut c_void, self.size);
        }
    }
}

struct WaylandState {
    compositor: Option<wl_compositor::WlCompositor>,
    shm: Option<wl_shm::WlShm>,
    seat: Option<wl_seat::WlSeat>,
    pointer: Option<wl_pointer::WlPointer>,
    layer_shell: Option<zwlr_layer_shell_v1::ZwlrLayerShellV1>,
    configured: bool,
    closed: bool,
    overlay_x: i32,
    overlay_y: i32,
    last_local_x: i32,
    last_local_y: i32,
    pending_events: Vec<OverlayEvent>,
}

impl WaylandState {
    fn new() -> Self {
        Self {
            compositor: None,
            shm: None,
            seat: None,
            pointer: None,
            layer_shell: None,
            configured: false,
            closed: false,
            overlay_x: 0,
            overlay_y: 0,
            last_local_x: 0,
            last_local_y: 0,
            pending_events: Vec::new(),
        }
    }
}

impl Dispatch<wl_registry::WlRegistry, ()> for WaylandState {
    fn event(
        state: &mut Self,
        registry: &wl_registry::WlRegistry,
        event: wl_registry::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        if let wl_registry::Event::Global {
            name,
            interface,
            version,
        } = event
        {
            match interface.as_str() {
                "wl_compositor" => {
                    state.compositor =
                        Some(registry.bind::<wl_compositor::WlCompositor, _, _>(name, version.min(4), qh, ()));
                }
                "wl_shm" => {
                    state.shm = Some(registry.bind::<wl_shm::WlShm, _, _>(name, 1, qh, ()));
                }
                "wl_seat" => {
                    state.seat =
                        Some(registry.bind::<wl_seat::WlSeat, _, _>(name, version.min(5), qh, ()));
                }
                "zwlr_layer_shell_v1" => {
                    state.layer_shell = Some(
                        registry.bind::<zwlr_layer_shell_v1::ZwlrLayerShellV1, _, _>(
                            name,
                            version.min(4),
                            qh,
                            (),
                        ),
                    );
                }
                _ => {}
            }
        }
    }
}

impl Dispatch<wl_compositor::WlCompositor, ()> for WaylandState {
    fn event(
        _: &mut Self,
        _: &wl_compositor::WlCompositor,
        _: wl_compositor::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<wl_shm::WlShm, ()> for WaylandState {
    fn event(
        _: &mut Self,
        _: &wl_shm::WlShm,
        _: wl_shm::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<wl_shm_pool::WlShmPool, ()> for WaylandState {
    fn event(
        _: &mut Self,
        _: &wl_shm_pool::WlShmPool,
        _: wl_shm_pool::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<wl_buffer::WlBuffer, ()> for WaylandState {
    fn event(
        _: &mut Self,
        _: &wl_buffer::WlBuffer,
        _: wl_buffer::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<wl_surface::WlSurface, ()> for WaylandState {
    fn event(
        _: &mut Self,
        _: &wl_surface::WlSurface,
        _: wl_surface::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<wl_region::WlRegion, ()> for WaylandState {
    fn event(
        _: &mut Self,
        _: &wl_region::WlRegion,
        _: wl_region::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<wl_output::WlOutput, ()> for WaylandState {
    fn event(
        _: &mut Self,
        _: &wl_output::WlOutput,
        _: wl_output::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<wl_seat::WlSeat, ()> for WaylandState {
    fn event(
        state: &mut Self,
        seat: &wl_seat::WlSeat,
        event: wl_seat::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        if let wl_seat::Event::Capabilities {
            capabilities: WEnum::Value(caps),
        } = event
        {
            if caps.contains(wl_seat::Capability::Pointer) && state.pointer.is_none() {
                state.pointer = Some(seat.get_pointer(qh, ()));
            }
        }
    }
}

impl Dispatch<wl_pointer::WlPointer, ()> for WaylandState {
    fn event(
        state: &mut Self,
        _: &wl_pointer::WlPointer,
        event: wl_pointer::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            wl_pointer::Event::Enter {
                surface_x,
                surface_y,
                ..
            }
            | wl_pointer::Event::Motion {
                surface_x,
                surface_y,
                ..
            } => {
                let lx = surface_x.round() as i32;
                let ly = surface_y.round() as i32;
                state.last_local_x = lx;
                state.last_local_y = ly;
                state.pending_events.push(OverlayEvent::MouseMove {
                    local_x: lx,
                    local_y: ly,
                    global_x: state.overlay_x + lx,
                    global_y: state.overlay_y + ly,
                });
            }
            wl_pointer::Event::Button {
                button,
                state: WEnum::Value(btn_state),
                ..
            } => {
                let lx = state.last_local_x;
                let ly = state.last_local_y;
                let gx = state.overlay_x + lx;
                let gy = state.overlay_y + ly;
                match (button, btn_state) {
                    (BTN_LEFT, wl_pointer::ButtonState::Pressed) => {
                        state.pending_events.push(OverlayEvent::LeftDown {
                            local_x: lx,
                            local_y: ly,
                            global_x: gx,
                            global_y: gy,
                        });
                    }
                    (BTN_LEFT, wl_pointer::ButtonState::Released) => {
                        state.pending_events.push(OverlayEvent::LeftUp {
                            local_x: lx,
                            local_y: ly,
                            global_x: gx,
                            global_y: gy,
                        });
                    }
                    (BTN_RIGHT, wl_pointer::ButtonState::Pressed) => {
                        state
                            .pending_events
                            .push(OverlayEvent::RightDown { local_x: lx, local_y: ly });
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }
}

impl Dispatch<zwlr_layer_shell_v1::ZwlrLayerShellV1, ()> for WaylandState {
    fn event(
        _: &mut Self,
        _: &zwlr_layer_shell_v1::ZwlrLayerShellV1,
        _: zwlr_layer_shell_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<zwlr_layer_surface_v1::ZwlrLayerSurfaceV1, ()> for WaylandState {
    fn event(
        state: &mut Self,
        layer_surface: &zwlr_layer_surface_v1::ZwlrLayerSurfaceV1,
        event: zwlr_layer_surface_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            zwlr_layer_surface_v1::Event::Configure { serial, .. } => {
                layer_surface.ack_configure(serial);
                state.configured = true;
            }
            zwlr_layer_surface_v1::Event::Closed => {
                state.closed = true;
                state.pending_events.push(OverlayEvent::Quit);
            }
            _ => {}
        }
    }
}

pub struct LayerShellOverlay {
    conn: Connection,
    queue: EventQueue<WaylandState>,
    qh: QueueHandle<WaylandState>,
    state: WaylandState,
    tracker: Box<dyn WaylandWindowTracker>,
    surface: wl_surface::WlSurface,
    layer_surface: zwlr_layer_surface_v1::ZwlrLayerSurfaceV1,
    shm_buf: Option<ShmBuffer>,
    visible: bool,
    width: u32,
    height: u32,
    last_rects: Vec<Rect>,
}

impl LayerShellOverlay {
    pub fn new(tracker: Box<dyn WaylandWindowTracker>) -> Result<Self, String> {
        let conn = Connection::connect_to_env()
            .map_err(|e| format!("Failed to connect to Wayland display: {e}"))?;
        let display = conn.display();
        let mut queue = conn.new_event_queue::<WaylandState>();
        let qh = queue.handle();
        let mut state = WaylandState::new();

        let _registry = display.get_registry(&qh, ());
        queue
            .roundtrip(&mut state)
            .map_err(|e| format!("Wayland registry roundtrip failed: {e}"))?;
        // Second roundtrip to receive seat capabilities
        queue
            .roundtrip(&mut state)
            .map_err(|e| format!("Wayland seat roundtrip failed: {e}"))?;

        let compositor = state
            .compositor
            .clone()
            .ok_or_else(|| "Wayland compositor global not available".to_string())?;
        let _shm = state
            .shm
            .clone()
            .ok_or_else(|| "Wayland wl_shm global not available".to_string())?;
        let layer_shell = state
            .layer_shell
            .clone()
            .ok_or_else(|| "Compositor does not support zwlr_layer_shell_v1".to_string())?;

        let surface = compositor.create_surface(&qh, ());
        let layer_surface = layer_shell.get_layer_surface(
            &surface,
            None,
            zwlr_layer_shell_v1::Layer::Overlay,
            "snowcat".to_string(),
            &qh,
            (),
        );
        layer_surface.set_anchor(
            zwlr_layer_surface_v1::Anchor::Top | zwlr_layer_surface_v1::Anchor::Left,
        );
        layer_surface.set_exclusive_zone(-1);
        layer_surface
            .set_keyboard_interactivity(zwlr_layer_surface_v1::KeyboardInteractivity::None);
        layer_surface.set_size(200, 100);
        layer_surface.set_margin(0, 0, 0, 0);

        // Start completely click-through
        let empty_region = compositor.create_region(&qh, ());
        surface.set_input_region(Some(&empty_region));
        empty_region.destroy();

        surface.commit();
        queue
            .roundtrip(&mut state)
            .map_err(|e| format!("Wayland layer-surface configure roundtrip failed: {e}"))?;

        Ok(Self {
            conn,
            queue,
            qh,
            state,
            tracker,
            surface,
            layer_surface,
            shm_buf: None,
            visible: false,
            width: 200,
            height: 100,
            last_rects: Vec::new(),
        })
    }

    fn apply_input_region(&self, rects: &[Rect]) {
        let Some(compositor) = &self.state.compositor else {
            return;
        };
        let region = compositor.create_region(&self.qh, ());
        for r in rects {
            if r.w > 0 && r.h > 0 {
                region.add(r.x, r.y, r.w, r.h);
            }
        }
        self.surface.set_input_region(Some(&region));
        region.destroy();
    }
}

impl PlatformOverlay for LayerShellOverlay {
    fn active_window(&mut self) -> Option<WindowInfo> {
        self.tracker.active_window()
    }

    fn window_by_id(&mut self, id: u64) -> Option<WindowInfo> {
        self.tracker.window_by_id(id)
    }

    fn window_at_point(&mut self, global_x: i32, global_y: i32) -> Option<WindowInfo> {
        self.tracker.window_at_point(global_x, global_y)
    }

    fn focus_window(&mut self, id: u64) {
        self.tracker.focus_window(id);
    }

    fn set_tracked_window(&mut self, _id: Option<u64>, _offset_x: i32, _offset_y: i32) {
        // Window geometry is updated via set_geometry each frame.
    }

    fn set_geometry(&mut self, x: i32, y: i32, width: u32, height: u32) {
        let width = width.max(1);
        let height = height.max(1);
        if self.state.overlay_x == x
            && self.state.overlay_y == y
            && self.width == width
            && self.height == height
        {
            return;
        }
        self.state.overlay_x = x;
        self.state.overlay_y = y;
        self.width = width;
        self.height = height;
        self.layer_surface.set_size(width, height);
        self.layer_surface.set_margin(y, 0, 0, x);
        self.surface.commit();
        let _ = self.conn.flush();
    }

    fn set_visible(&mut self, visible: bool) {
        if self.visible == visible {
            return;
        }
        self.visible = visible;
        if !visible {
            self.apply_input_region(&[]);
            self.surface.attach(None, 0, 0);
            self.surface.commit();
            let _ = self.conn.flush();
        } else {
            self.apply_input_region(&self.last_rects);
        }
    }

    fn set_interactive_rects(&mut self, rects: &[Rect]) {
        if self.last_rects == rects {
            return;
        }
        self.last_rects.clear();
        self.last_rects.extend_from_slice(rects);
        if self.visible {
            self.apply_input_region(rects);
        }
    }

    fn present(&mut self, fb: &FrameBuffer) {
        if !self.visible || !self.state.configured || fb.width == 0 || fb.height == 0 {
            return;
        }
        let needs_alloc = match &self.shm_buf {
            Some(b) => b.width != fb.width || b.height != fb.height,
            None => true,
        };
        if needs_alloc {
            if let Some(shm) = &self.state.shm {
                match ShmBuffer::new(shm, &self.qh, fb.width, fb.height) {
                    Ok(buf) => self.shm_buf = Some(buf),
                    Err(_) => return,
                }
            }
        }
        if let Some(buf) = &mut self.shm_buf {
            let (dx, dy, dw, dh) = fb.damage_rect();
            if dw <= 0 || dh <= 0 {
                return;
            }
            buf.write_pixels(&fb.data);
            self.surface.attach(Some(&buf.buffer), 0, 0);
            self.surface.damage_buffer(dx, dy, dw, dh);
            self.surface.commit();
            let _ = self.conn.flush();
        }
    }

    fn poll_events(&mut self) -> Vec<OverlayEvent> {
        let _ = self.queue.dispatch_pending(&mut self.state);
        if let Some(guard) = self.conn.prepare_read() {
            let mut pfd = PollFd {
                fd: guard.connection_fd().as_raw_fd(),
                events: POLLIN,
                revents: 0,
            };
            let rc = unsafe { poll(&mut pfd, 1, 0) };
            if rc > 0 {
                let _ = guard.read();
                let _ = self.queue.dispatch_pending(&mut self.state);
            } else {
                drop(guard);
            }
        }
        std::mem::take(&mut self.state.pending_events)
    }

    fn wait_for_events(&mut self, max_wait: Duration) {
        let deadline = Instant::now() + max_wait;
        loop {
            let _ = self.conn.flush();
            let _ = self.queue.dispatch_pending(&mut self.state);
            if !self.state.pending_events.is_empty() || self.state.closed {
                break;
            }
            let now = Instant::now();
            if now >= deadline {
                break;
            }
            let remaining_ms = (deadline - now).as_millis().min(i32::MAX as u128) as i32;
            if remaining_ms <= 0 {
                break;
            }
            if let Some(guard) = self.conn.prepare_read() {
                let mut pfd = PollFd {
                    fd: guard.connection_fd().as_raw_fd(),
                    events: POLLIN,
                    revents: 0,
                };
                let rc = unsafe { poll(&mut pfd, 1, remaining_ms) };
                if rc > 0 {
                    let _ = guard.read();
                } else {
                    drop(guard);
                }
            }
        }
    }
}
