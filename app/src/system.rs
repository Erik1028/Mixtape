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

/// What the taskbar leaves of the first screen: left, top, right, bottom, in pixels.
#[cfg(windows)]
pub fn room() -> Option<(i32, i32, i32, i32)> {
    use windows::Win32::Foundation::RECT;
    use windows::Win32::UI::WindowsAndMessaging::{SPI_GETWORKAREA, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW};
    let mut r = RECT::default();
    // SAFETY: it writes one RECT, and there is one.
    let asked = unsafe { SystemParametersInfoW(SPI_GETWORKAREA, 0, Some((&raw mut r).cast()), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)) };
    (asked.is_ok() && r.right > r.left && r.bottom > r.top).then_some((r.left, r.top, r.right, r.bottom))
}

#[cfg(not(windows))]
pub fn room() -> Option<(i32, i32, i32, i32)> {
    None
}

/// A window to this place, even a maximized one: left, top, wide, high.
#[cfg(windows)]
pub fn put_window(window: isize, [x, y, w, h]: [i32; 4]) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{SWP_NOACTIVATE, SWP_NOZORDER, SetWindowPos};
    // SAFETY: a plain call. If there is no such window any more it says so.
    let _ = unsafe { SetWindowPos(HWND(window as *mut _), None, x, y, w, h, SWP_NOZORDER | SWP_NOACTIVATE) };
}
