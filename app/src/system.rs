//! What Windows is set to.
#![allow(unsafe_code)]

/// Whether things in windows may move: "Animation effects" in Windows' settings.
#[cfg(windows)]
pub fn has_motion() -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{SPI_GETCLIENTAREAANIMATION, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW};
    let mut on = windows::core::BOOL(1);
    // SAFETY: it writes one BOOL, and there is one.
    let asked = unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some((&raw mut on).cast()), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)) };
    asked.is_err() || on.as_bool()
}

#[cfg(not(windows))]
pub fn has_motion() -> bool {
    true
}

/// A window to this place, even a maximized one: left, top, wide, high.
#[cfg(windows)]
pub fn put_window(window: isize, [x, y, w, h]: [i32; 4]) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{SWP_NOACTIVATE, SWP_NOZORDER, SetWindowPos};
    // SAFETY: a plain call. If there is no such window any more it says so.
    let _ = unsafe { SetWindowPos(HWND(window as *mut _), None, x, y, w, h, SWP_NOZORDER | SWP_NOACTIVATE) };
}
