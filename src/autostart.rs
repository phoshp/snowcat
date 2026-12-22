/// Synchronizes OS login autostart registration for the current executable.
/// Enabled by default unless the user disables `autostart` in the tray menu or `config.toml`.
pub fn sync(enabled: bool) {
    #[cfg(target_os = "linux")]
    linux::sync(enabled);

    #[cfg(target_os = "windows")]
    windows_impl::sync(enabled);
}

#[cfg(target_os = "linux")]
mod linux {
    use std::env;
    use std::fs;
    use std::path::PathBuf;

    fn desktop_entry_path() -> Option<PathBuf> {
        let base = env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
        Some(base.join("autostart").join("snowcat.desktop"))
    }

    pub fn sync(enabled: bool) {
        let Some(path) = desktop_entry_path() else {
            return;
        };
        if !enabled {
            let _ = fs::remove_file(path);
            return;
        }
        let Ok(exe) = env::current_exe() else {
            return;
        };
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let exe_escaped = exe.to_string_lossy().replace('"', "\\\"");
        let content = format!(
            "[Desktop Entry]\n\
             Type=Application\n\
             Name=SnowCat\n\
             Comment=Pixel-art desktop cat that clears snow from your active window\n\
             Exec=\"{exe_escaped}\"\n\
             Terminal=false\n\
             X-GNOME-Autostart-enabled=true\n"
        );
        let _ = fs::write(path, content);
    }
}

#[cfg(target_os = "windows")]
mod windows_impl {
    use std::env;
    use windows::core::w;
    use windows::Win32::System::Registry::{
        RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER,
        KEY_SET_VALUE, REG_SZ,
    };

    pub fn sync(enabled: bool) {
        unsafe {
            let mut hkey = HKEY::default();
            let subkey = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
            if RegOpenKeyExW(HKEY_CURRENT_USER, subkey, 0, KEY_SET_VALUE, &mut hkey).is_err() {
                return;
            }
            let value_name = w!("SnowCat");
            if enabled {
                if let Ok(exe) = env::current_exe() {
                    let quoted = format!("\"{}\"", exe.to_string_lossy());
                    let wide: Vec<u16> = quoted.encode_utf16().chain(std::iter::once(0)).collect();
                    let bytes = std::slice::from_raw_parts(
                        wide.as_ptr() as *const u8,
                        wide.len() * std::mem::size_of::<u16>(),
                    );
                    let _ = RegSetValueExW(hkey, value_name, 0, REG_SZ, Some(bytes));
                }
            } else {
                let _ = RegDeleteValueW(hkey, value_name);
            }
            let _ = RegCloseKey(hkey);
        }
    }
}
