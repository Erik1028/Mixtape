//! Text on the computer's clipboard.

#[cfg(windows)]
pub use of_windows::{get, put};

#[cfg(windows)]
#[allow(unsafe_code)]
mod of_windows {
    use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL};
    use windows::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, GetClipboardData, OpenClipboard, SetClipboardData};
    use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock};

    /// CF_UNICODETEXT
    const TEXT: u32 = 13;

    /// While this lives the clipboard is ours.
    struct Open;

    impl Open {
        fn new() -> Option<Open> {
            // Another program may have it for a moment. SAFETY: closed again when this is dropped.
            (0..5).find_map(|i| {
                std::thread::sleep(std::time::Duration::from_millis(i * 10));
                unsafe { OpenClipboard(None) }.ok().map(|_| Open)
            })
        }
    }

    impl Drop for Open {
        fn drop(&mut self) {
            // SAFETY: it was opened by us.
            let _ = unsafe { CloseClipboard() };
        }
    }

    pub fn get() -> Option<String> {
        let _open = Open::new()?;
        // SAFETY: what Windows gives us stays its own; it is read only within its size, while it is locked.
        unsafe {
            let there = HGLOBAL(GetClipboardData(TEXT).ok()?.0);
            let from = GlobalLock(there) as *const u16;
            if from.is_null() {
                return None;
            }
            let all = std::slice::from_raw_parts(from, GlobalSize(there) / 2);
            let text = String::from_utf16_lossy(all.split(|c| *c == 0).next().unwrap_or_default());
            let _ = GlobalUnlock(there);
            Some(text)
        }
    }

    pub fn put(text: &str) {
        let wide: Vec<u16> = text.encode_utf16().chain([0]).collect();
        let Some(_open) = Open::new() else { return };
        // SAFETY: the memory is as big as what is written to it, and Windows' own once it has taken it.
        unsafe {
            let Ok(memory) = GlobalAlloc(GMEM_MOVEABLE, wide.len() * 2) else { return };
            let to = GlobalLock(memory) as *mut u16;
            if !to.is_null() {
                std::ptr::copy_nonoverlapping(wide.as_ptr(), to, wide.len());
                let _ = GlobalUnlock(memory);
                let _ = EmptyClipboard();
                if SetClipboardData(TEXT, Some(HANDLE(memory.0))).is_ok() {
                    return;
                }
            }
            let _ = GlobalFree(Some(memory));
        }
    }
}

#[cfg(not(windows))]
pub use of_others::{get, put};

#[cfg(not(windows))]
mod of_others {
    use arboard::Clipboard;
    use std::sync::{Mutex, PoisonError};

    /// It is kept: what was put there is asked of us for as long as nothing else is.
    static OURS: Mutex<Option<Clipboard>> = Mutex::new(None);

    fn with<T>(does: impl FnOnce(&mut Clipboard) -> Result<T, arboard::Error>) -> Option<T> {
        let mut ours = OURS.lock().unwrap_or_else(PoisonError::into_inner);
        if ours.is_none() {
            *ours = Clipboard::new().ok();
        }
        does(ours.as_mut()?).ok()
    }

    pub fn get() -> Option<String> {
        with(|c| c.get_text())
    }

    pub fn put(text: &str) {
        with(|c| c.set_text(text));
    }
}

#[cfg(all(test, windows))]
#[allow(unsafe_code)]
mod tests {
    use super::*;
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::System::StationsAndDesktops::{CreateWindowStationW, GetProcessWindowStation, GetUserObjectInformationW, SetProcessWindowStation, UOI_NAME};

    #[test]
    fn there_and_back() {
        // A clipboard of its own: that of whoever sits here isn't touched.
        let mut name = [0u16; 64];
        // SAFETY: plain calls; the station lives as long as the tests, and the name has room for so many bytes.
        unsafe {
            CreateWindowStationW(None, 0, 0x037F, None).and_then(|s| SetProcessWindowStation(s)).unwrap();
            GetUserObjectInformationW(HANDLE(GetProcessWindowStation().unwrap().0), UOI_NAME, Some(name.as_mut_ptr().cast()), 128, None).unwrap();
        }
        assert!(!String::from_utf16_lossy(&name).starts_with("WinSta0"), "that is the one in use");
        for text in ["Árvíztűrő 東京 🎵", "", "x"] {
            put(text);
            assert_eq!(get().as_deref(), Some(text));
        }
    }
}
