use crate::menu::Rect;
use crate::platform::{OverlayEvent, PlatformOverlay, WindowInfo};
use crate::renderer::FrameBuffer;
use std::ffi::c_void;
use std::mem::{size_of, zeroed};
use windows::core::w;
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_EXTENDED_FRAME_BOUNDS};
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetDC, GetMonitorInfoW,
    MonitorFromWindow, ReleaseDC, SelectObject, AC_SRC_ALPHA, AC_SRC_OVER, BITMAPINFO,
    BITMAPINFOHEADER, BI_RGB, BLENDFUNCTION, DIB_RGB_COLORS, HBITMAP, HDC, MONITORINFO,
    MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetAncestor, GetClassNameW,
    GetForegroundWindow, GetWindowLongPtrW, GetWindowRect, IsIconic, IsWindowVisible, IsZoomed,
    PeekMessageW, RegisterClassW, SetForegroundWindow, SetWindowLongPtrW, SetWindowPos, ShowWindow,
    TranslateMessage, UpdateLayeredWindow, WindowFromPoint, GA_ROOT, GWLP_USERDATA, HTCLIENT,
    HTTRANSPARENT, HWND_TOPMOST, MSG, PM_REMOVE, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
    SW_HIDE, SW_SHOWNOACTIVATE, ULW_ALPHA, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE,
    WM_NCHITTEST, WM_QUIT, WM_RBUTTONDOWN, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

struct SharedState {
    interactive_rects: Vec<Rect>,
    events: Vec<OverlayEvent>,
    win_x: i32,
    win_y: i32,
    dragging: bool,
}

pub struct Win32Overlay {
    hwnd: HWND,
    state: Box<SharedState>,
    visible: bool,
    width: u32,
    height: u32,
    mem_dc: HDC,
    dib_bitmap: HBITMAP,
    dib_bits: *mut u8,
    dib_w: u32,
    dib_h: u32,
}

impl Win32Overlay {
    pub fn new() -> Result<Self, String> {
        unsafe {
            let hinstance = GetModuleHandleW(None)
                .map_err(|e| format!("GetModuleHandleW failed: {e}"))?;
            let class_name = w!("SnowCatOverlayWindowClass");

            let wc = WNDCLASSW {
                lpfnWndProc: Some(wnd_proc),
                hInstance: hinstance.into(),
                lpszClassName: class_name,
                ..Default::default()
            };
            RegisterClassW(&wc);

            let mut state = Box::new(SharedState {
                interactive_rects: Vec::new(),
                events: Vec::new(),
                win_x: 0,
                win_y: 0,
                dragging: false,
            });

            let hwnd = CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                class_name,
                w!("SnowCat"),
                WS_POPUP,
                0,
                0,
                200,
                100,
                None,
                None,
                hinstance,
                None,
            )
            .map_err(|e| format!("CreateWindowExW failed: {e}"))?;

            let state_ptr: *mut SharedState = &mut *state;
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, state_ptr as isize);

            let screen_dc = GetDC(None);
            let mem_dc = CreateCompatibleDC(screen_dc);
            ReleaseDC(None, screen_dc);

            Ok(Self {
                hwnd,
                state,
                visible: false,
                width: 200,
                height: 100,
                mem_dc,
                dib_bitmap: HBITMAP::default(),
                dib_bits: std::ptr::null_mut(),
                dib_w: 0,
                dib_h: 0,
            })
        }
    }

    fn ensure_dib(&mut self, w: u32, h: u32) {
        if self.dib_w == w && self.dib_h == h && !self.dib_bits.is_null() {
            return;
        }
        unsafe {
            if !self.dib_bitmap.is_invalid() {
                let _ = DeleteObject(self.dib_bitmap);
                self.dib_bitmap = HBITMAP::default();
                self.dib_bits = std::ptr::null_mut();
            }
            let bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w as i32,
                    biHeight: -(h as i32), // top-down
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bits: *mut c_void = std::ptr::null_mut();
            if let Ok(bmp) = CreateDIBSection(self.mem_dc, &bmi, DIB_RGB_COLORS, &mut bits, None, 0)
            {
                SelectObject(self.mem_dc, bmp);
                self.dib_bitmap = bmp;
                self.dib_bits = bits as *mut u8;
                self.dib_w = w;
                self.dib_h = h;
            }
        }
    }

    fn inspect_hwnd(&self, hwnd: HWND) -> Option<WindowInfo> {
        unsafe {
            if hwnd.is_invalid() || hwnd == self.hwnd {
                return None;
            }
            if !IsWindowVisible(hwnd).as_bool() || IsIconic(hwnd).as_bool() {
                return None;
            }
            // Skip desktop / taskbar / shell windows
            let mut class_buf = [0u16; 64];
            let len = GetClassNameW(hwnd, &mut class_buf);
            if len > 0 {
                let name = String::from_utf16_lossy(&class_buf[..len as usize]);
                if matches!(
                    name.as_str(),
                    "Shell_TrayWnd"
                        | "Shell_SecondaryTrayWnd"
                        | "Progman"
                        | "WorkerW"
                        | "SnowCatOverlayWindowClass"
                ) {
                    return None;
                }
            }

            let mut rect = RECT::default();
            let dwm_ok = DwmGetWindowAttribute(
                hwnd,
                DWMWA_EXTENDED_FRAME_BOUNDS,
                &mut rect as *mut RECT as *mut c_void,
                size_of::<RECT>() as u32,
            )
            .is_ok();
            if !dwm_ok && GetWindowRect(hwnd, &mut rect).is_err() {
                return None;
            }

            let width = rect.right - rect.left;
            let height = rect.bottom - rect.top;
            if width < 60 || height < 40 {
                return None;
            }

            let is_maximized = IsZoomed(hwnd).as_bool();

            // Fullscreen detection against monitor bounds
            let mut is_fullscreen = false;
            let hmon = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
            let mut mi: MONITORINFO = zeroed();
            mi.cbSize = size_of::<MONITORINFO>() as u32;
            if GetMonitorInfoW(hmon, &mut mi).as_bool() {
                let m = mi.rcMonitor;
                let mut raw_rect = RECT::default();
                let _ = GetWindowRect(hwnd, &mut raw_rect);
                if raw_rect.left <= m.left
                    && raw_rect.top <= m.top
                    && raw_rect.right >= m.right
                    && raw_rect.bottom >= m.bottom
                    && !is_maximized
                {
                    is_fullscreen = true;
                }
            }

            Some(WindowInfo {
                id: hwnd.0 as usize as u64,
                x: rect.left,
                y: rect.top,
                width,
                height,
                is_maximized: is_maximized || rect.top <= 4,
                is_fullscreen,
            })
        }
    }
}

impl Drop for Win32Overlay {
    fn drop(&mut self) {
        unsafe {
            if !self.dib_bitmap.is_invalid() {
                let _ = DeleteObject(self.dib_bitmap);
            }
            if !self.mem_dc.is_invalid() {
                let _ = DeleteDC(self.mem_dc);
            }
        }
    }
}

impl PlatformOverlay for Win32Overlay {
    fn active_window(&mut self) -> Option<WindowInfo> {
        let hwnd = unsafe { GetForegroundWindow() };
        self.inspect_hwnd(hwnd)
    }

    fn window_by_id(&mut self, id: u64) -> Option<WindowInfo> {
        let hwnd = HWND(id as usize as *mut c_void);
        self.inspect_hwnd(hwnd)
    }

    fn window_at_point(&mut self, global_x: i32, global_y: i32) -> Option<WindowInfo> {
        unsafe {
            let hwnd = WindowFromPoint(POINT {
                x: global_x,
                y: global_y,
            });
            if hwnd.is_invalid() {
                return None;
            }
            let root = GetAncestor(hwnd, GA_ROOT);
            self.inspect_hwnd(root)
        }
    }

    fn focus_window(&mut self, id: u64) {
        unsafe {
            let hwnd = HWND(id as usize as *mut c_void);
            let _ = SetForegroundWindow(hwnd);
        }
    }

    fn set_geometry(&mut self, x: i32, y: i32, width: u32, height: u32) {
        self.state.win_x = x;
        self.state.win_y = y;
        self.width = width.max(1);
        self.height = height.max(1);
        unsafe {
            let _ = SetWindowPos(
                self.hwnd,
                HWND_TOPMOST,
                x,
                y,
                self.width as i32,
                self.height as i32,
                SWP_NOACTIVATE,
            );
        }
    }

    fn set_visible(&mut self, visible: bool) {
        if self.visible == visible {
            return;
        }
        self.visible = visible;
        unsafe {
            let _ = ShowWindow(self.hwnd, if visible { SW_SHOWNOACTIVATE } else { SW_HIDE });
            if visible {
                let _ = SetWindowPos(
                    self.hwnd,
                    HWND_TOPMOST,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE,
                );
            }
        }
    }

    fn set_interactive_rects(&mut self, rects: &[Rect]) {
        self.state.interactive_rects.clear();
        self.state.interactive_rects.extend_from_slice(rects);
    }

    fn present(&mut self, fb: &FrameBuffer) {
        if !self.visible || fb.width == 0 || fb.height == 0 {
            return;
        }
        self.ensure_dib(fb.width, fb.height);
        if self.dib_bits.is_null() {
            return;
        }
        unsafe {
            std::ptr::copy_nonoverlapping(fb.data.as_ptr(), self.dib_bits, fb.data.len());
            let dst_pt = POINT {
                x: self.state.win_x,
                y: self.state.win_y,
            };
            let size = SIZE {
                cx: fb.width as i32,
                cy: fb.height as i32,
            };
            let src_pt = POINT { x: 0, y: 0 };
            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: 255,
                AlphaFormat: AC_SRC_ALPHA as u8,
            };
            let screen_dc = GetDC(None);
            let _ = UpdateLayeredWindow(
                self.hwnd,
                screen_dc,
                Some(&dst_pt),
                Some(&size),
                self.mem_dc,
                Some(&src_pt),
                COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            );
            ReleaseDC(None, screen_dc);
        }
    }

    fn poll_events(&mut self) -> Vec<OverlayEvent> {
        unsafe {
            let mut msg = MSG::default();
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                if msg.message == WM_QUIT {
                    self.state.events.push(OverlayEvent::Quit);
                }
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        std::mem::take(&mut self.state.events)
    }
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut SharedState;
    if ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let state = &mut *ptr;

    let lo_i16 = (lparam.0 & 0xFFFF) as u16 as i16 as i32;
    let hi_i16 = ((lparam.0 >> 16) & 0xFFFF) as u16 as i16 as i32;

    match msg {
        WM_NCHITTEST => {
            let local_x = lo_i16 - state.win_x;
            let local_y = hi_i16 - state.win_y;
            if state.dragging
                || state
                    .interactive_rects
                    .iter()
                    .any(|r| r.contains(local_x, local_y))
            {
                return LRESULT(HTCLIENT as isize);
            }
            return LRESULT(HTTRANSPARENT as isize);
        }
        WM_MOUSEMOVE => {
            state.events.push(OverlayEvent::MouseMove {
                local_x: lo_i16,
                local_y: hi_i16,
                global_x: state.win_x + lo_i16,
                global_y: state.win_y + hi_i16,
            });
            return LRESULT(0);
        }
        WM_LBUTTONDOWN => {
            state.dragging = true;
            let _ = SetCapture(hwnd);
            state.events.push(OverlayEvent::LeftDown {
                local_x: lo_i16,
                local_y: hi_i16,
                global_x: state.win_x + lo_i16,
                global_y: state.win_y + hi_i16,
            });
            return LRESULT(0);
        }
        WM_LBUTTONUP => {
            state.dragging = false;
            let _ = ReleaseCapture();
            state.events.push(OverlayEvent::LeftUp {
                local_x: lo_i16,
                local_y: hi_i16,
                global_x: state.win_x + lo_i16,
                global_y: state.win_y + hi_i16,
            });
            return LRESULT(0);
        }
        WM_RBUTTONDOWN => {
            state.events.push(OverlayEvent::RightDown {
                local_x: lo_i16,
                local_y: hi_i16,
            });
            return LRESULT(0);
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}
