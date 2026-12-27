//! Only one Mixtape at a time: a second start brings the first one's window up.

use std::hash::{Hash, Hasher};

#[cfg(windows)]
pub use of_windows::Only;
#[cfg(not(windows))]
pub use of_others::{Only, call, when_called};

/// The kind of window ours is, for finding it.
#[cfg(windows)]
pub const CLASS: &str = "MixtapeRust";

/// One for each folder of settings.
fn number(data: &std::path::Path) -> u64 {
    let mut hasher = std::hash::DefaultHasher::new();
    data.to_string_lossy().to_lowercase().hash(&mut hasher);
    hasher.finish()
}

#[cfg(windows)]
#[allow(unsafe_code)]
mod of_windows {
    use super::{CLASS, number};
    use std::path::Path;
    use windows::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE};
    use windows::Win32::System::Threading::CreateMutexW;
    use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, IsIconic, SW_RESTORE, SetForegroundWindow, ShowWindow};
    use windows::core::{HSTRING, PCWSTR};

    pub struct Only(HANDLE);

    impl Only {
        /// None if there is one already, with the same settings; it is brought up if that is wanted.
        pub fn new(data: &Path, bring_up: bool) -> Option<Only> {
            let name = HSTRING::from(format!("Local\\{CLASS}-{:016x}", number(data)));
            // SAFETY: plain calls with strings that outlive them.
            unsafe {
                let handle = CreateMutexW(None, false, &name).ok()?;
                if GetLastError() != ERROR_ALREADY_EXISTS {
                    return Some(Only(handle));
                }
                let _ = CloseHandle(handle);
                if bring_up && let Ok(window) = FindWindowW(&HSTRING::from(CLASS), PCWSTR::null()) {
                    if IsIconic(window).as_bool() {
                        let _ = ShowWindow(window, SW_RESTORE);
                    }
                    let _ = SetForegroundWindow(window);
                }
            }
            None
        }
    }

    impl Drop for Only {
        fn drop(&mut self) {
            // SAFETY: ours, and used no more.
            let _ = unsafe { CloseHandle(self.0) };
        }
    }
}

/// The first one holds a file, and hears of the others through a socket.
#[cfg(not(windows))]
mod of_others {
    use super::number;
    use std::fs::{File, TryLockError};
    use std::os::unix::net::{UnixListener, UnixStream};
    use std::path::{Path, PathBuf};
    use std::sync::{Mutex, PoisonError};

    static CALLED: Mutex<Option<Box<dyn Fn() + Send>>> = Mutex::new(None);

    /// What the first one does when another one is started.
    pub fn when_called(does: impl Fn() + Send + 'static) {
        *CALLED.lock().unwrap_or_else(PoisonError::into_inner) = Some(Box::new(does));
    }

    pub fn call() {
        CALLED.lock().unwrap_or_else(PoisonError::into_inner).iter().for_each(|c| c());
    }

    pub struct Only {
        _held: Option<File>,
        way: PathBuf,
    }

    impl Only {
        /// None if there is one already, with the same settings; it is brought up if that is wanted.
        pub fn new(data: &Path, bring_up: bool) -> Option<Only> {
            let folder = std::env::var_os("XDG_RUNTIME_DIR").map_or_else(std::env::temp_dir, PathBuf::from);
            let way = folder.join(format!("mixtape-{:016x}", number(data)));
            let _ = std::fs::create_dir_all(data);
            let held = File::create(data.join("in use")).ok();
            if held.as_ref().is_some_and(|f| matches!(f.try_lock(), Err(TryLockError::WouldBlock))) {
                if bring_up {
                    let _ = UnixStream::connect(&way);
                }
                return None;
            }
            // One that crashed left it there.
            let _ = std::fs::remove_file(&way);
            if let Ok(door) = UnixListener::bind(&way) {
                let wait = move || {
                    door.incoming().flatten().for_each(|_| call());
                };
                let _ = std::thread::Builder::new().name("once".into()).spawn(wait);
            }
            Some(Only { _held: held, way })
        }
    }

    impl Drop for Only {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.way);
        }
    }

    #[test]
    fn the_second_one_calls_the_first() {
        let data = std::env::temp_dir().join(format!("mixtape-once-{}", std::process::id()));
        let first = Only::new(&data, true).unwrap();
        let (tell, told) = std::sync::mpsc::channel();
        when_called(move || _ = tell.send(()));
        assert!(Only::new(&data, true).is_none());
        told.recv_timeout(std::time::Duration::from_secs(5)).unwrap();
        assert!(Only::new(&data, false).is_none() && told.try_recv().is_err());
        drop(first);
        assert!(Only::new(&data, false).is_some());
        let _ = std::fs::remove_dir_all(&data);
    }
}
