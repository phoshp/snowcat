use crate::config::AppConfig;
use crate::menu::MenuAction;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};

pub struct TrayHandle {
    rx: Receiver<MenuAction>,
    shared_cfg: Arc<Mutex<AppConfig>>,
    #[cfg(target_os = "linux")]
    linux_handle: Option<ksni::blocking::Handle<linux_tray::SnowCatTray>>,
}

impl TrayHandle {
    pub fn spawn(cfg: &AppConfig) -> Self {
        let (tx, rx) = mpsc::channel();
        let shared_cfg = Arc::new(Mutex::new(cfg.clone()));

        #[cfg(target_os = "linux")]
        let linux_handle = linux_tray::spawn(tx, Arc::clone(&shared_cfg));

        #[cfg(target_os = "windows")]
        windows_tray::spawn(tx, Arc::clone(&shared_cfg));

        Self {
            rx,
            shared_cfg,
            #[cfg(target_os = "linux")]
            linux_handle,
        }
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
    use crate::config::{CatPalette, SnowIntensity};
    use crate::sprites::{cat_frame, recolor_pixel, CatPose};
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
            let (frame, _) = cat_frame(CatPose::Sit, 0);
            // ARGB32 network byte order (big-endian: A, R, G, B)
            let mut data = Vec::with_capacity(frame.width * frame.height * 4);
            for y in 0..frame.height {
                for x in 0..frame.width {
                    let c = recolor_pixel(frame.pixels[y * frame.width + x], cfg.palette, x, y);
                    data.push(c.3);
                    data.push(c.0);
                    data.push(c.1);
                    data.push(c.2);
                }
            }
            vec![Icon {
                width: frame.width as i32,
                height: frame.height as i32,
                data,
            }]
        }

        fn menu(&self) -> Vec<MenuItem<Self>> {
            let cfg = self.cfg.lock().map(|g| g.clone()).unwrap_or_default();
            let pal_idx = CatPalette::ALL
                .iter()
                .position(|&p| p == cfg.palette)
                .unwrap_or(0);
            let snow_idx = SnowIntensity::ALL
                .iter()
                .position(|&s| s == cfg.snow_intensity)
                .unwrap_or(1);
            let scale_idx = (cfg.scale.clamp(1, 3) - 1) as usize;

            vec![
                MenuItem::SubMenu(SubMenu {
                    label: "Kedi Rengi".into(),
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
                MenuItem::SubMenu(SubMenu {
                    label: "Kar Yogunlugu".into(),
                    submenu: vec![MenuItem::RadioGroup(RadioGroup {
                        selected: snow_idx,
                        select: Box::new(|this: &mut Self, idx| {
                            if let Some(&s) = SnowIntensity::ALL.get(idx) {
                                let _ = this.tx.send(MenuAction::SetSnowIntensity(s));
                            }
                        }),
                        options: SnowIntensity::ALL
                            .iter()
                            .map(|s| RadioItem {
                                label: s.label().into(),
                                ..Default::default()
                            })
                            .collect(),
                    })],
                    ..Default::default()
                }),
                MenuItem::SubMenu(SubMenu {
                    label: "Boyut".into(),
                    submenu: vec![MenuItem::RadioGroup(RadioGroup {
                        selected: scale_idx,
                        select: Box::new(|this: &mut Self, idx| {
                            let _ = this.tx.send(MenuAction::SetScale((idx as u32) + 1));
                        }),
                        options: vec![
                            RadioItem {
                                label: "1x (Kucuk)".into(),
                                ..Default::default()
                            },
                            RadioItem {
                                label: "2x (Orta)".into(),
                                ..Default::default()
                            },
                            RadioItem {
                                label: "3x (Buyuk)".into(),
                                ..Default::default()
                            },
                        ],
                    })],
                    ..Default::default()
                }),
                MenuItem::Checkmark(CheckmarkItem {
                    label: "Noel Sapkasi".into(),
                    checked: cfg.santa_hat,
                    activate: Box::new(|this: &mut Self| {
                        let _ = this.tx.send(MenuAction::ToggleSantaHat);
                    }),
                    ..Default::default()
                }),
                MenuItem::Checkmark(CheckmarkItem {
                    label: "Duraklat".into(),
                    checked: cfg.paused,
                    activate: Box::new(|this: &mut Self| {
                        let _ = this.tx.send(MenuAction::TogglePause);
                    }),
                    ..Default::default()
                }),
                MenuItem::Standard(StandardItem {
                    label: "Kari Simdi Temizle".into(),
                    activate: Box::new(|this: &mut Self| {
                        let _ = this.tx.send(MenuAction::ClearSnowNow);
                    }),
                    ..Default::default()
                }),
                MenuItem::Separator,
                MenuItem::Standard(StandardItem {
                    label: "Cikis".into(),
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
    use std::mem::size_of;
    use std::thread;
    use windows::core::{w, PCWSTR};
    use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::Shell::{
        Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu,
        DispatchMessageW, GetCursorPos, GetMessageW, GetWindowLongPtrW, LoadIconW,
        RegisterClassW, SetForegroundWindow, SetWindowLongPtrW, TrackPopupMenu, TranslateMessage,
        GWLP_USERDATA, HWND_MESSAGE, IDI_APPLICATION, MF_CHECKED, MF_SEPARATOR, MF_STRING,
        MF_UNCHECKED, MSG, TPM_BOTTOMALIGN, TPM_LEFTALIGN, TPM_RETURNCMD, WM_APP, WM_LBUTTONUP,
        WM_RBUTTONUP, WNDCLASSW, WINDOW_EX_STYLE, WINDOW_STYLE,
    };

    const WM_TRAY: u32 = WM_APP + 1;
    const CMD_PALETTE: usize = 1001;
    const CMD_SNOW: usize = 1002;
    const CMD_SCALE: usize = 1003;
    const CMD_HAT: usize = 1004;
    const CMD_PAUSE: usize = 1005;
    const CMD_CLEAR: usize = 1006;
    const CMD_QUIT: usize = 1007;

    struct TrayCtx {
        tx: Sender<MenuAction>,
        cfg: Arc<Mutex<AppConfig>>,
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

            let mut nid = NOTIFYICONDATAW {
                cbSize: size_of::<NOTIFYICONDATAW>() as u32,
                hWnd: hwnd,
                uID: 1,
                uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
                uCallbackMessage: WM_TRAY,
                hIcon: LoadIconW(None, IDI_APPLICATION).unwrap_or_default(),
                ..Default::default()
            };
            let tip: Vec<u16> = "SnowCat - Kar Temizleyen Kedi\0".encode_utf16().collect();
            let copy_len = tip.len().min(nid.szTip.len());
            nid.szTip[..copy_len].copy_from_slice(&tip[..copy_len]);

            let _ = Shell_NotifyIconW(NIM_ADD, &nid);

            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }

            let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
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
                    let s_pal = to_wide(&format!("Kedi Rengi: {}", cfg.palette.label()));
                    let s_snow = to_wide(&format!("Kar Yogunlugu: {}", cfg.snow_intensity.label()));
                    let s_scale = to_wide(&format!("Boyut: {}x", cfg.scale));
                    let s_hat = to_wide("Noel Sapkasi");
                    let s_pause = to_wide("Duraklat");
                    let s_clear = to_wide("Kari Simdi Temizle");
                    let s_quit = to_wide("Cikis");

                    let _ = AppendMenuW(hmenu, MF_STRING, CMD_PALETTE, PCWSTR(s_pal.as_ptr()));
                    let _ = AppendMenuW(hmenu, MF_STRING, CMD_SNOW, PCWSTR(s_snow.as_ptr()));
                    let _ = AppendMenuW(hmenu, MF_STRING, CMD_SCALE, PCWSTR(s_scale.as_ptr()));
                    let _ = AppendMenuW(
                        hmenu,
                        MF_STRING | if cfg.santa_hat { MF_CHECKED } else { MF_UNCHECKED },
                        CMD_HAT,
                        PCWSTR(s_hat.as_ptr()),
                    );
                    let _ = AppendMenuW(
                        hmenu,
                        MF_STRING | if cfg.paused { MF_CHECKED } else { MF_UNCHECKED },
                        CMD_PAUSE,
                        PCWSTR(s_pause.as_ptr()),
                    );
                    let _ = AppendMenuW(hmenu, MF_STRING, CMD_CLEAR, PCWSTR(s_clear.as_ptr()));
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
                        CMD_SNOW => Some(MenuAction::CycleSnowIntensity),
                        CMD_SCALE => Some(MenuAction::CycleScale),
                        CMD_HAT => Some(MenuAction::ToggleSantaHat),
                        CMD_PAUSE => Some(MenuAction::TogglePause),
                        CMD_CLEAR => Some(MenuAction::ClearSnowNow),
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
