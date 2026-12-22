use crate::config::AppConfig;
use crate::menu::MenuAction;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};

pub struct TrayHandle {
    tx: Sender<MenuAction>,
    rx: Receiver<MenuAction>,
    shared_cfg: Arc<Mutex<AppConfig>>,
    #[cfg(target_os = "linux")]
    linux_handle: Option<ksni::blocking::Handle<linux_tray::SnowCatTray>>,
}

impl TrayHandle {
    pub fn spawn(cfg: &AppConfig, spawn_platform_tray: bool) -> Self {
        let (tx, rx) = mpsc::channel();
        let shared_cfg = Arc::new(Mutex::new(cfg.clone()));

        #[cfg(target_os = "linux")]
        let linux_handle = if spawn_platform_tray {
            linux_tray::spawn(tx.clone(), Arc::clone(&shared_cfg))
        } else {
            None
        };

        #[cfg(target_os = "windows")]
        if spawn_platform_tray {
            windows_tray::spawn(tx.clone(), Arc::clone(&shared_cfg));
        }

        Self {
            tx,
            rx,
            shared_cfg,
            #[cfg(target_os = "linux")]
            linux_handle,
        }
    }

    pub fn sender(&self) -> Sender<MenuAction> {
        self.tx.clone()
    }

    pub fn sync_config(&self, cfg: &AppConfig) {
        if let Ok(mut guard) = self.shared_cfg.lock() {
            *guard = cfg.clone();
        }
        #[cfg(target_os = "linux")]
        if let Some(ref handle) = self.linux_handle {
            handle.update(|_| {});
        }
    }

    pub fn poll_actions(&self) -> Vec<MenuAction> {
        let mut out = Vec::new();
        while let Ok(act) = self.rx.try_recv() {
            out.push(act);
        }
        out
    }
}

#[cfg(target_os = "linux")]
mod linux_tray {
    use super::*;
    use crate::config::CatPalette;
    use crate::sprites::{app_icon, recolor_pixel};
    use ksni::blocking::TrayMethods;
    use ksni::menu::{CheckmarkItem, RadioGroup, RadioItem, StandardItem, SubMenu};
    use ksni::{Icon, MenuItem, Tray};

    pub struct SnowCatTray {
        tx: Sender<MenuAction>,
        cfg: Arc<Mutex<AppConfig>>,
    }

    impl Tray for SnowCatTray {
        fn id(&self) -> String {
            "snowcat".into()
        }

        fn title(&self) -> String {
            "SnowCat".into()
        }

        fn icon_pixmap(&self) -> Vec<Icon> {
            let cfg = self.cfg.lock().map(|g| g.clone()).unwrap_or_default();
            let icon = app_icon();
            // ARGB32 network byte order (big-endian: A, R, G, B)
            let mut data = Vec::with_capacity(icon.width * icon.height * 4);
            for y in 0..icon.height {
                for x in 0..icon.width {
                    let c = recolor_pixel(icon.pixels[y * icon.width + x], cfg.palette, x, y);
                    data.push(c.3);
                    data.push(c.0);
                    data.push(c.1);
                    data.push(c.2);
                }
            }
            vec![Icon {
                width: icon.width as i32,
                height: icon.height as i32,
                data,
            }]
        }

        fn menu(&self) -> Vec<MenuItem<Self>> {
            let cfg = self.cfg.lock().map(|g| g.clone()).unwrap_or_default();
            let pal_idx = CatPalette::ALL
                .iter()
                .position(|&p| p == cfg.palette)
                .unwrap_or(0);

            vec![
                MenuItem::SubMenu(SubMenu {
                    label: "Cat Color".into(),
                    submenu: vec![MenuItem::RadioGroup(RadioGroup {
                        selected: pal_idx,
                        select: Box::new(|this: &mut Self, idx| {
                            if let Some(&pal) = CatPalette::ALL.get(idx) {
                                let _ = this.tx.send(MenuAction::SetPalette(pal));
                            }
                        }),
                        options: CatPalette::ALL
                            .iter()
                            .map(|p| RadioItem {
                                label: p.label().into(),
                                ..Default::default()
                            })
                            .collect(),
                    })],
                    ..Default::default()
                }),
                MenuItem::Standard(StandardItem {
                    label: "Clear Snow".into(),
                    activate: Box::new(|this: &mut Self| {
                        let _ = this.tx.send(MenuAction::ClearSnowNow);
                    }),
                    ..Default::default()
                }),
                MenuItem::Checkmark(CheckmarkItem {
                    label: "Pause".into(),
                    checked: cfg.paused,
                    activate: Box::new(|this: &mut Self| {
                        let _ = this.tx.send(MenuAction::TogglePause);
                    }),
                    ..Default::default()
                }),
                MenuItem::Checkmark(CheckmarkItem {
                    label: "Start at Login".into(),
                    checked: cfg.autostart,
                    activate: Box::new(|this: &mut Self| {
                        let _ = this.tx.send(MenuAction::ToggleAutostart);
                    }),
                    ..Default::default()
                }),
                MenuItem::Separator,
                MenuItem::Standard(StandardItem {
                    label: "Quit".into(),
                    activate: Box::new(|this: &mut Self| {
                        let _ = this.tx.send(MenuAction::Quit);
                    }),
                    ..Default::default()
                }),
            ]
        }
    }

    pub fn spawn(
        tx: Sender<MenuAction>,
        cfg: Arc<Mutex<AppConfig>>,
    ) -> Option<ksni::blocking::Handle<SnowCatTray>> {
        let tray = SnowCatTray { tx, cfg };
        tray.spawn().ok()
    }
}

#[cfg(target_os = "windows")]
mod windows_tray {
    use super::*;
    use crate::sprites::app_icon;
    use std::ffi::c_void;
    use std::mem::size_of;
    use std::thread;
    use windows::core::{w, PCWSTR};
    use windows::Win32::Foundation::{BOOL, HWND, LPARAM, LRESULT, POINT, WPARAM};
    use windows::Win32::Graphics::Gdi::{
        CreateBitmap, CreateDIBSection, DeleteObject, GetDC, ReleaseDC, BITMAPINFO,
        BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS,
    };
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::Shell::{
        Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        AppendMenuW, CreateIconIndirect, CreatePopupMenu, CreateWindowExW, DefWindowProcW,
        DestroyIcon, DestroyMenu, DispatchMessageW, GetCursorPos, GetMessageW, GetWindowLongPtrW,
        LoadIconW, RegisterClassW, SetForegroundWindow, SetWindowLongPtrW, TrackPopupMenu,
        TranslateMessage, GWLP_USERDATA, HICON, HWND_MESSAGE, ICONINFO, IDI_APPLICATION,
        MF_CHECKED, MF_SEPARATOR, MF_STRING, MF_UNCHECKED, MSG, TPM_BOTTOMALIGN, TPM_LEFTALIGN,
        TPM_RETURNCMD, WM_APP, WM_LBUTTONUP, WM_RBUTTONUP, WNDCLASSW, WINDOW_EX_STYLE,
        WINDOW_STYLE,
    };

    const WM_TRAY: u32 = WM_APP + 1;
    const CMD_PALETTE: usize = 1001;
    const CMD_CLEAR: usize = 1002;
    const CMD_PAUSE: usize = 1003;
    const CMD_AUTOSTART: usize = 1004;
    const CMD_QUIT: usize = 1005;

    struct TrayCtx {
        tx: Sender<MenuAction>,
        cfg: Arc<Mutex<AppConfig>>,
    }

    /// Creates a native 32bpp Win32 HICON from the embedded 32x32 PixelLab SnowCat PNG.
    unsafe fn create_app_hicon() -> Option<HICON> {
        let icon = app_icon();
        let w = icon.width as i32;
        let h = icon.height as i32;

        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h, // top-down
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };

        let dc = GetDC(None);
        let mut bits: *mut c_void = std::ptr::null_mut();
        let color_bmp = CreateDIBSection(dc, &bmi, DIB_RGB_COLORS, &mut bits, None, 0).ok();
        ReleaseDC(None, dc);
        let color_bmp = color_bmp?;
        if bits.is_null() {
            let _ = DeleteObject(color_bmp);
            return None;
        }

        // Write BGRA pixels
        let dst = std::slice::from_raw_parts_mut(bits as *mut u8, (w * h * 4) as usize);
        for (i, p) in icon.pixels.iter().enumerate() {
            dst[i * 4] = p.2;     // B
            dst[i * 4 + 1] = p.1; // G
            dst[i * 4 + 2] = p.0; // R
            dst[i * 4 + 3] = p.3; // A
        }

        let mask_bmp = CreateBitmap(w, h, 1, 1, None);
        let ii = ICONINFO {
            fIcon: BOOL(1),
            xHotspot: 0,
            yHotspot: 0,
            hbmMask: mask_bmp,
            hbmColor: color_bmp,
        };
        let hicon = CreateIconIndirect(&ii).ok();
        let _ = DeleteObject(color_bmp);
        let _ = DeleteObject(mask_bmp);
        hicon
    }

    pub fn spawn(tx: Sender<MenuAction>, cfg: Arc<Mutex<AppConfig>>) {
        thread::spawn(move || unsafe {
            let Ok(hinstance) = GetModuleHandleW(None) else {
                return;
            };
            let class_name = w!("SnowCatTrayHiddenClass");
            let wc = WNDCLASSW {
                lpfnWndProc: Some(tray_wnd_proc),
                hInstance: hinstance.into(),
                lpszClassName: class_name,
                ..Default::default()
            };
            RegisterClassW(&wc);

            let Ok(hwnd) = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                class_name,
                w!("SnowCatTray"),
                WINDOW_STYLE(0),
                0,
                0,
                0,
                0,
                HWND_MESSAGE,
                None,
                hinstance,
                None,
            ) else {
                return;
            };

            let mut ctx = Box::new(TrayCtx { tx, cfg });
            let ctx_ptr: *mut TrayCtx = &mut *ctx;
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, ctx_ptr as isize);

            let custom_icon = create_app_hicon();
            let hicon = custom_icon
                .unwrap_or_else(|| LoadIconW(None, IDI_APPLICATION).unwrap_or_default());

            let mut nid = NOTIFYICONDATAW {
                cbSize: size_of::<NOTIFYICONDATAW>() as u32,
                hWnd: hwnd,
                uID: 1,
                uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
                uCallbackMessage: WM_TRAY,
                hIcon: hicon,
                ..Default::default()
            };
            let tip: Vec<u16> = "SnowCat\0".encode_utf16().collect();
            let copy_len = tip.len().min(nid.szTip.len());
            nid.szTip[..copy_len].copy_from_slice(&tip[..copy_len]);

            let _ = Shell_NotifyIconW(NIM_ADD, &nid);

            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }

            let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
            if let Some(ic) = custom_icon {
                let _ = DestroyIcon(ic);
            }
        });
    }

    fn to_wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    unsafe extern "system" fn tray_wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        if msg == WM_TRAY && (lparam.0 as u32 == WM_RBUTTONUP || lparam.0 as u32 == WM_LBUTTONUP) {
            let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut TrayCtx;
            if !ptr.is_null() {
                let ctx = &*ptr;
                let cfg = ctx.cfg.lock().map(|g| g.clone()).unwrap_or_default();
                if let Ok(hmenu) = CreatePopupMenu() {
                    let s_pal = to_wide(&format!("Cat: {}", cfg.palette.label()));
                    let s_clear = to_wide("Clear Snow");
                    let s_pause = to_wide("Pause");
                    let s_auto = to_wide("Start at Login");
                    let s_quit = to_wide("Quit");

                    let _ = AppendMenuW(hmenu, MF_STRING, CMD_PALETTE, PCWSTR(s_pal.as_ptr()));
                    let _ = AppendMenuW(hmenu, MF_STRING, CMD_CLEAR, PCWSTR(s_clear.as_ptr()));
                    let _ = AppendMenuW(
                        hmenu,
                        MF_STRING | if cfg.paused { MF_CHECKED } else { MF_UNCHECKED },
                        CMD_PAUSE,
                        PCWSTR(s_pause.as_ptr()),
                    );
                    let _ = AppendMenuW(
                        hmenu,
                        MF_STRING | if cfg.autostart { MF_CHECKED } else { MF_UNCHECKED },
                        CMD_AUTOSTART,
                        PCWSTR(s_auto.as_ptr()),
                    );
                    let _ = AppendMenuW(hmenu, MF_SEPARATOR, 0, PCWSTR::null());
                    let _ = AppendMenuW(hmenu, MF_STRING, CMD_QUIT, PCWSTR(s_quit.as_ptr()));

                    let mut pt = POINT::default();
                    let _ = GetCursorPos(&mut pt);
                    let _ = SetForegroundWindow(hwnd);
                    let cmd = TrackPopupMenu(
                        hmenu,
                        TPM_LEFTALIGN | TPM_BOTTOMALIGN | TPM_RETURNCMD,
                        pt.x,
                        pt.y,
                        0,
                        hwnd,
                        None,
                    );
                    let _ = DestroyMenu(hmenu);

                    let action = match cmd.0 as usize {
                        CMD_PALETTE => Some(MenuAction::CyclePalette),
                        CMD_CLEAR => Some(MenuAction::ClearSnowNow),
                        CMD_PAUSE => Some(MenuAction::TogglePause),
                        CMD_AUTOSTART => Some(MenuAction::ToggleAutostart),
                        CMD_QUIT => Some(MenuAction::Quit),
                        _ => None,
                    };
                    if let Some(a) = action {
                        let _ = ctx.tx.send(a);
                    }
                }
            }
            return LRESULT(0);
        }
        DefWindowProcW(hwnd, msg, wparam, lparam)
    }
}
