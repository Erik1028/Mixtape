//! Only one Mixtape at a time: a second start brings the first one's window up.
#![allow(unsafe_code)]

use std::hash::{Hash, Hasher};
use std::path::Path;
use windows::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, IsIconic, SW_RESTORE, SetForegroundWindow, ShowWindow};
use windows::core::{HSTRING, PCWSTR};

/// The kind of window ours is, for finding it.
pub const CLASS: &str = "MixtapeRust";

pub struct Only(HANDLE);

impl Only {
    /// None if there is one already, with the same settings; it is brought up if that is wanted.
    pub fn new(data: &Path, bring_up: bool) -> Option<Only> {
        let mut hasher = std::hash::DefaultHasher::new();
        data.to_string_lossy().to_lowercase().hash(&mut hasher);
        let name = HSTRING::from(format!("Local\\{CLASS}-{:016x}", hasher.finish()));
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
