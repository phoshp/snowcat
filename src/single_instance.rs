#[cfg(target_os = "windows")]
mod imp {
    use windows::core::w;
    use windows::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE};
    use windows::Win32::System::Threading::CreateMutexW;

    pub struct SingleInstanceGuard {
        handle: HANDLE,
    }

    impl Drop for SingleInstanceGuard {
        fn drop(&mut self) {
            unsafe {
                let _ = CloseHandle(self.handle);
            }
        }
    }

    pub fn acquire() -> Option<SingleInstanceGuard> {
        unsafe {
            let handle =
                CreateMutexW(None, false, w!("Local\\SnowCatSingleInstanceMutex")).ok()?;
            if GetLastError() == ERROR_ALREADY_EXISTS {
                let _ = CloseHandle(handle);
                return None;
            }
            Some(SingleInstanceGuard { handle })
        }
    }
}

#[cfg(target_os = "linux")]
mod imp {
    use std::fs::{File, OpenOptions};
    use std::os::fd::AsRawFd;
    use std::path::PathBuf;

    const LOCK_EX: i32 = 2;
    const LOCK_NB: i32 = 4;

    extern "C" {
        fn flock(fd: i32, operation: i32) -> i32;
        fn getuid() -> u32;
    }

    pub struct SingleInstanceGuard {
        _file: File,
    }

    fn lock_path() -> PathBuf {
        if let Ok(dir) = std::env::var("XDG_RUNTIME_DIR") {
            if !dir.is_empty() {
                return PathBuf::from(dir).join("snowcat.lock");
            }
        }
        let uid = unsafe { getuid() };
        PathBuf::from(format!("/tmp/snowcat-{uid}.lock"))
    }

    pub fn acquire() -> Option<SingleInstanceGuard> {
        let path = lock_path();
        let file = OpenOptions::new()
            .create(true)
            .read(true)
            .write(true)
            .open(&path)
            .ok()?;
        let rc = unsafe { flock(file.as_raw_fd(), LOCK_EX | LOCK_NB) };
        if rc != 0 {
            return None;
        }
        Some(SingleInstanceGuard { _file: file })
    }
}

#[cfg(not(any(target_os = "windows", target_os = "linux")))]
mod imp {
    pub struct SingleInstanceGuard;

    pub fn acquire() -> Option<SingleInstanceGuard> {
        Some(SingleInstanceGuard)
    }
}

pub use imp::SingleInstanceGuard;

/// Acquire a per-user single-instance lock.
/// Returns `None` if another SnowCat instance is already running.
pub fn acquire() -> Option<SingleInstanceGuard> {
    imp::acquire()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prevents_second_instance_while_guard_held() {
        let guard = acquire().expect("first instance lock should succeed");
        assert!(
            acquire().is_none(),
            "second instance lock should fail while first is held"
        );
        drop(guard);
        assert!(
            acquire().is_some(),
            "lock should be acquirable again after guard is dropped"
        );
    }
}
