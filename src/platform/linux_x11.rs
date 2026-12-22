use crate::menu::Rect;
use crate::platform::{OverlayEvent, PlatformOverlay, WindowInfo};
use crate::renderer::FrameBuffer;
use std::os::fd::AsRawFd;
use std::time::{Duration, Instant};
use x11rb::connection::Connection;
use x11rb::protocol::shape::{self, ConnectionExt as ShapeExt};
use x11rb::protocol::xproto::{
    self, Atom, AtomEnum, ChangeWindowAttributesAux, ClientMessageData, ClientMessageEvent,
    ColormapAlloc, ConfigureWindowAux, ConnectionExt, CreateGCAux, CreateWindowAux, EventMask,
    ImageFormat, MapState, Rectangle, StackMode, VisualClass, Window, WindowClass,
};
use x11rb::protocol::Event;
use x11rb::rust_connection::RustConnection;

#[repr(C)]
struct PollFd {
    fd: i32,
    events: i16,
    revents: i16,
}
const POLLIN: i16 = 0x0001;

extern "C" {
    fn poll(fds: *mut PollFd, nfds: usize, timeout: i32) -> i32;
}

const MIN_WINDOW_WIDTH: i32 = 320;
const MIN_WINDOW_HEIGHT: i32 = 200;

struct Atoms {
    net_active_window: Atom,
    net_client_list_stacking: Atom,
    net_frame_extents: Atom,
    gtk_frame_extents: Atom,
    wm_transient_for: Atom,
    net_wm_state: Atom,
    net_wm_state_fullscreen: Atom,
    net_wm_state_max_vert: Atom,
    net_wm_window_type: Atom,
    net_wm_window_type_normal: Atom,
    ignored_types: Vec<Atom>,
}

impl Atoms {
    fn intern(conn: &RustConnection) -> Result<Self, String> {
        let get = |name: &str| -> Result<Atom, String> {
            conn.intern_atom(false, name.as_bytes())
                .map_err(|e| format!("intern_atom({name}) failed: {e}"))?
                .reply()
                .map_err(|e| format!("intern_atom reply({name}) failed: {e}"))
                .map(|r| r.atom)
        };
        let ignored_names = [
            "_NET_WM_WINDOW_TYPE_DESKTOP",
            "_NET_WM_WINDOW_TYPE_DOCK",
            "_NET_WM_WINDOW_TYPE_TOOLBAR",
            "_NET_WM_WINDOW_TYPE_MENU",
            "_NET_WM_WINDOW_TYPE_UTILITY",
            "_NET_WM_WINDOW_TYPE_SPLASH",
            "_NET_WM_WINDOW_TYPE_DIALOG",
            "_NET_WM_WINDOW_TYPE_DROPDOWN_MENU",
            "_NET_WM_WINDOW_TYPE_POPUP_MENU",
            "_NET_WM_WINDOW_TYPE_TOOLTIP",
            "_NET_WM_WINDOW_TYPE_NOTIFICATION",
            "_NET_WM_WINDOW_TYPE_COMBO",
            "_NET_WM_WINDOW_TYPE_DND",
        ];
        let mut ignored_types = Vec::with_capacity(ignored_names.len());
        for name in ignored_names {
            ignored_types.push(get(name)?);
        }

        Ok(Self {
            net_active_window: get("_NET_ACTIVE_WINDOW")?,
            net_client_list_stacking: get("_NET_CLIENT_LIST_STACKING")?,
            net_frame_extents: get("_NET_FRAME_EXTENTS")?,
            gtk_frame_extents: get("_GTK_FRAME_EXTENTS")?,
            wm_transient_for: get("WM_TRANSIENT_FOR")?,
            net_wm_state: get("_NET_WM_STATE")?,
            net_wm_state_fullscreen: get("_NET_WM_STATE_FULLSCREEN")?,
            net_wm_state_max_vert: get("_NET_WM_STATE_MAXIMIZED_VERT")?,
            net_wm_window_type: get("_NET_WM_WINDOW_TYPE")?,
            net_wm_window_type_normal: get("_NET_WM_WINDOW_TYPE_NORMAL")?,
            ignored_types,
        })
    }
}

pub struct X11Overlay {
    conn: RustConnection,
    root: Window,
    overlay_win: Window,
    gc: u32,
    depth: u8,
    atoms: Atoms,
    visible: bool,
    x: i32,
    y: i32,
    width: u32,
    height: u32,
    last_rects: Vec<Rect>,
    tracked_win: Option<Window>,
    tracked_parent: Option<Window>,
    offset_x: i32,
    offset_y: i32,
    pending_events: Vec<OverlayEvent>,
}

impl X11Overlay {
    pub fn new() -> Result<Self, String> {
        let (conn, screen_num) = RustConnection::connect(None)
            .map_err(|e| format!("Failed to connect to X11 display (is DISPLAY set?): {e}"))?;
        let screen = &conn.setup().roots[screen_num];
        let root = screen.root;

        let (depth, visual_id) =
            find_argb_visual(screen).unwrap_or((screen.root_depth, screen.root_visual));

        let colormap = conn
            .generate_id()
            .map_err(|e| format!("generate_id colormap failed: {e}"))?;
        conn.create_colormap(ColormapAlloc::NONE, colormap, root, visual_id)
            .map_err(|e| format!("create_colormap failed: {e}"))?;

        let overlay_win = conn
            .generate_id()
            .map_err(|e| format!("generate_id window failed: {e}"))?;

        let event_mask =
            EventMask::BUTTON_PRESS | EventMask::BUTTON_RELEASE | EventMask::POINTER_MOTION;

        let win_aux = CreateWindowAux::new()
            .background_pixel(0)
            .border_pixel(0)
            .colormap(colormap)
            .override_redirect(1)
            .event_mask(event_mask);

        conn.create_window(
            depth,
            overlay_win,
            root,
            0,
            0,
            200,
            100,
            0,
            WindowClass::INPUT_OUTPUT,
            visual_id,
            &win_aux,
        )
        .map_err(|e| format!("create_window failed: {e}"))?;

        let gc = conn
            .generate_id()
            .map_err(|e| format!("generate_id gc failed: {e}"))?;
        conn.create_gc(gc, overlay_win, &CreateGCAux::new())
            .map_err(|e| format!("create_gc failed: {e}"))?;

        let atoms = Atoms::intern(&conn)?;

        let _ = conn.shape_rectangles(
            shape::SO::SET,
            shape::SK::INPUT,
            xproto::ClipOrdering::UNSORTED,
            overlay_win,
            0,
            0,
            &[],
        );

        let _ = conn.flush();

        Ok(Self {
            conn,
            root,
            overlay_win,
            gc,
            depth,
            atoms,
            visible: false,
            x: 0,
            y: 0,
            width: 200,
            height: 100,
            last_rects: Vec::new(),
            tracked_win: None,
            tracked_parent: None,
            offset_x: 0,
            offset_y: 0,
            pending_events: Vec::new(),
        })
    }

    fn get_u32_prop(&self, win: Window, atom: Atom) -> Vec<u32> {
        let Ok(cookie) = self.conn.get_property(false, win, atom, AtomEnum::ANY, 0, 64) else {
            return Vec::new();
        };
        let Ok(reply) = cookie.reply() else {
            return Vec::new();
        };
        reply.value32().map(|iter| iter.collect()).unwrap_or_default()
    }

    fn is_ignored_window(&self, win: Window) -> bool {
        if win == 0 || win == self.root || win == self.overlay_win {
            return true;
        }
        // Ignore transient popups / modal dialogs
        let transient = self.get_u32_prop(win, self.atoms.wm_transient_for);
        if transient.first().copied().unwrap_or(0) != 0 {
            return true;
        }
        let types = self.get_u32_prop(win, self.atoms.net_wm_window_type);
        if !types.is_empty() {
            if types.iter().any(|t| self.atoms.ignored_types.contains(t)) {
                return true;
            }
            if !types.contains(&self.atoms.net_wm_window_type_normal) {
                return true;
            }
        }
        false
    }

    fn inspect_window(&self, win: Window) -> Option<WindowInfo> {
        if self.is_ignored_window(win) {
            return None;
        }
        let attrs = self.conn.get_window_attributes(win).ok()?.reply().ok()?;
        if attrs.map_state != MapState::VIEWABLE {
            return None;
        }
        let geom = self.conn.get_geometry(win).ok()?.reply().ok()?;
        let trans = self
            .conn
            .translate_coordinates(win, self.root, 0, 0)
            .ok()?
            .reply()
            .ok()?;

        // Handle CSD invisible shadow margins (_GTK_FRAME_EXTENTS) vs WM-reparented frames (_NET_FRAME_EXTENTS)
        let gtk_ext = self.get_u32_prop(win, self.atoms.gtk_frame_extents);
        let net_ext = self.get_u32_prop(win, self.atoms.net_frame_extents);

        let (x, y, width, height) = if gtk_ext.len() >= 4 {
            let (gl, gr, gt, gb) = (
                gtk_ext[0] as i32,
                gtk_ext[1] as i32,
                gtk_ext[2] as i32,
                gtk_ext[3] as i32,
            );
            (
                (trans.dst_x as i32) + gl,
                (trans.dst_y as i32) + gt,
                (geom.width as i32) - gl - gr,
                (geom.height as i32) - gt - gb,
            )
        } else if net_ext.len() >= 4 {
            let (nl, nr, nt, nb) = (
                net_ext[0] as i32,
                net_ext[1] as i32,
                net_ext[2] as i32,
                net_ext[3] as i32,
            );
            (
                (trans.dst_x as i32) - nl,
                (trans.dst_y as i32) - nt,
                (geom.width as i32) + nl + nr,
                (geom.height as i32) + nt + nb,
            )
        } else {
            (
                trans.dst_x as i32,
                trans.dst_y as i32,
                geom.width as i32,
                geom.height as i32,
            )
        };

        if width < MIN_WINDOW_WIDTH || height < MIN_WINDOW_HEIGHT {
            return None;
        }

        let states = self.get_u32_prop(win, self.atoms.net_wm_state);
        let is_fullscreen = states.contains(&self.atoms.net_wm_state_fullscreen);
        let is_maximized = states.contains(&self.atoms.net_wm_state_max_vert);

        Some(WindowInfo {
            id: win as u64,
            x,
            y,
            width,
            height,
            monitor_top: 0,
            is_maximized,
            is_fullscreen,
        })
    }
}

impl PlatformOverlay for X11Overlay {
    fn active_window(&mut self) -> Option<WindowInfo> {
        let vals = self.get_u32_prop(self.root, self.atoms.net_active_window);
        let active = *vals.first()?;
        self.inspect_window(active)
    }

    fn window_by_id(&mut self, id: u64) -> Option<WindowInfo> {
        self.inspect_window(id as Window)
    }

    fn window_at_point(&mut self, global_x: i32, global_y: i32) -> Option<WindowInfo> {
        let stacking = self.get_u32_prop(self.root, self.atoms.net_client_list_stacking);
        for &win in stacking.iter().rev() {
            if let Some(info) = self.inspect_window(win) {
                if global_x >= info.x
                    && global_x < info.x + info.width
                    && global_y >= info.y
                    && global_y < info.y + info.height
                {
                    return Some(info);
                }
            }
        }
        None
    }

    fn focus_window(&mut self, id: u64) {
        let win = id as Window;
        let ev = ClientMessageEvent {
            response_type: xproto::CLIENT_MESSAGE_EVENT,
            format: 32,
            sequence: 0,
            window: win,
            type_: self.atoms.net_active_window,
            data: ClientMessageData::from([1u32, x11rb::CURRENT_TIME, 0, 0, 0]),
        };
        let _ = self.conn.send_event(
            false,
            self.root,
            EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY,
            ev,
        );
        let _ = self.conn.flush();
    }

    fn set_tracked_window(&mut self, id: Option<u64>, offset_x: i32, offset_y: i32) {
        self.offset_x = offset_x;
        self.offset_y = offset_y;
        let next = id.map(|v| v as Window);
        if self.tracked_win == next {
            return;
        }
        // Unsubscribe from previous tracked window / WM frame
        if let Some(old) = self.tracked_win.take() {
            let _ = self.conn.change_window_attributes(
                old,
                &ChangeWindowAttributesAux::new().event_mask(EventMask::NO_EVENT),
            );
        }
        if let Some(old_p) = self.tracked_parent.take() {
            let _ = self.conn.change_window_attributes(
                old_p,
                &ChangeWindowAttributesAux::new().event_mask(EventMask::NO_EVENT),
            );
        }
        if let Some(w) = next {
            self.tracked_win = Some(w);
            let _ = self.conn.change_window_attributes(
                w,
                &ChangeWindowAttributesAux::new().event_mask(EventMask::STRUCTURE_NOTIFY),
            );
            // Also watch reparenting WM frame if present
            if let Ok(cookie) = self.conn.query_tree(w) {
                if let Ok(tree) = cookie.reply() {
                    if tree.parent != 0 && tree.parent != self.root {
                        self.tracked_parent = Some(tree.parent);
                        let _ = self.conn.change_window_attributes(
                            tree.parent,
                            &ChangeWindowAttributesAux::new()
                                .event_mask(EventMask::STRUCTURE_NOTIFY),
                        );
                    }
                }
            }
            let _ = self.conn.flush();
        }
    }

    fn set_geometry(&mut self, x: i32, y: i32, width: u32, height: u32) {
        let width = width.max(1);
        let height = height.max(1);
        if self.x == x && self.y == y && self.width == width && self.height == height {
            return;
        }
        self.x = x;
        self.y = y;
        self.width = width;
        self.height = height;
        let aux = ConfigureWindowAux::new()
            .x(x)
            .y(y)
            .width(width)
            .height(height)
            .stack_mode(StackMode::ABOVE);
        let _ = self.conn.configure_window(self.overlay_win, &aux);
        let _ = self.conn.flush();
    }

    fn set_visible(&mut self, visible: bool) {
        if self.visible == visible {
            return;
        }
        self.visible = visible;
        if visible {
            let _ = self.conn.map_window(self.overlay_win);
            let _ = self.conn.configure_window(
                self.overlay_win,
                &ConfigureWindowAux::new().stack_mode(StackMode::ABOVE),
            );
        } else {
            let _ = self.conn.unmap_window(self.overlay_win);
        }
        let _ = self.conn.flush();
    }

    fn set_interactive_rects(&mut self, rects: &[Rect]) {
        if self.last_rects == rects {
            return;
        }
        self.last_rects.clear();
        self.last_rects.extend_from_slice(rects);

        let x_rects: Vec<Rectangle> = rects
            .iter()
            .filter(|r| r.w > 0 && r.h > 0)
            .map(|r| Rectangle {
                x: r.x.clamp(i16::MIN as i32, i16::MAX as i32) as i16,
                y: r.y.clamp(i16::MIN as i32, i16::MAX as i32) as i16,
                width: r.w.clamp(1, u16::MAX as i32) as u16,
                height: r.h.clamp(1, u16::MAX as i32) as u16,
            })
            .collect();

        let _ = self.conn.shape_rectangles(
            shape::SO::SET,
            shape::SK::INPUT,
            xproto::ClipOrdering::UNSORTED,
            self.overlay_win,
            0,
            0,
            &x_rects,
        );
        let _ = self.conn.flush();
    }

    fn present(&mut self, fb: &FrameBuffer) {
        if !self.visible || fb.width == 0 || fb.height == 0 {
            return;
        }
        let stride = (fb.width as usize) * 4;
        let strip_h = (65536 / stride.max(4)).clamp(1, 32) as u32;
        let mut row = 0u32;
        while row < fb.height {
            let h = strip_h.min(fb.height - row);
            let start = (row as usize) * stride;
            let end = start + (h as usize) * stride;
            let _ = self.conn.put_image(
                ImageFormat::Z_PIXMAP,
                self.overlay_win,
                self.gc,
                fb.width as u16,
                h as u16,
                0,
                row as i16,
                0,
                self.depth,
                &fb.data[start..end],
            );
            row += h;
        }
        let _ = self.conn.flush();
    }

    fn poll_events(&mut self) -> Vec<OverlayEvent> {
        self.drain_x11_events();
        std::mem::take(&mut self.pending_events)
    }

    fn wait_for_events(&mut self, max_wait: Duration) {
        let deadline = Instant::now() + max_wait;
        let fd = self.conn.stream().as_raw_fd();
        loop {
            self.drain_x11_events();
            let now = Instant::now();
            if now >= deadline {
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
}

impl X11Overlay {
    fn drain_x11_events(&mut self) {
        let mut moved = false;
        while let Ok(Some(ev)) = self.conn.poll_for_event() {
            match ev {
                Event::ConfigureNotify(c) => {
                    if self.tracked_win == Some(c.window) || self.tracked_parent == Some(c.window)
                    {
                        moved = true;
                    }
                }
                Event::MotionNotify(m) => {
                    self.pending_events.push(OverlayEvent::MouseMove {
                        local_x: m.event_x as i32,
                        local_y: m.event_y as i32,
                        global_x: m.root_x as i32,
                        global_y: m.root_y as i32,
                    });
                }
                Event::ButtonPress(b) => match b.detail {
                    1 => self.pending_events.push(OverlayEvent::LeftDown {
                        local_x: b.event_x as i32,
                        local_y: b.event_y as i32,
                        global_x: b.root_x as i32,
                        global_y: b.root_y as i32,
                    }),
                    3 => self.pending_events.push(OverlayEvent::RightDown {
                        local_x: b.event_x as i32,
                        local_y: b.event_y as i32,
                    }),
                    _ => {}
                },
                Event::ButtonRelease(b) => {
                    if b.detail == 1 {
                        self.pending_events.push(OverlayEvent::LeftUp {
                            local_x: b.event_x as i32,
                            local_y: b.event_y as i32,
                            global_x: b.root_x as i32,
                            global_y: b.root_y as i32,
                        });
                    }
                }
                _ => {}
            }
        }
        if moved {
            if let Some(w) = self.tracked_win {
                if let Some(info) = self.inspect_window(w) {
                    let ox = info.x + self.offset_x;
                    let oy = info.y + self.offset_y;
                    self.set_geometry(ox, oy, self.width, self.height);
                }
            }
        }
    }
}

fn find_argb_visual(screen: &xproto::Screen) -> Option<(u8, u32)> {
    for depth in &screen.allowed_depths {
        if depth.depth == 32 {
            for vis in &depth.visuals {
                if vis.class == VisualClass::TRUE_COLOR {
                    return Some((32, vis.visual_id));
                }
            }
        }
    }
    None
}
