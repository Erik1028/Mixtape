//! Windows' drives: which there are, letting go of one, and hearing of new ones.
#![allow(unsafe_code)]

use super::Sign;
use crate::words::{say, t};
use mixtape_core::put::Said;
use std::mem::{offset_of, size_of};
use std::path::{Path, PathBuf};
use std::time::Duration;
use windows::Win32::Foundation::{CloseHandle, GENERIC_READ, GENERIC_WRITE, HANDLE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Storage::IscsiDisc::{IOCTL_SCSI_PASS_THROUGH, SCSI_PASS_THROUGH};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_READ, FILE_SHARE_WRITE, FlushFileBuffers, GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDrives, OPEN_EXISTING, QueryDosDeviceW,
};
use windows::Win32::System::Diagnostics::Debug::{SEM_FAILCRITICALERRORS, SetErrorMode};
use windows::Win32::System::IO::DeviceIoControl;
use windows::Win32::System::Ioctl::{FSCTL_DISMOUNT_VOLUME, FSCTL_LOCK_VOLUME, IOCTL_STORAGE_EJECT_MEDIA, IOCTL_STORAGE_MEDIA_REMOVAL};
use windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::{WM_DEVICECHANGE, WM_QUERYENDSESSION};
use windows::core::HSTRING;

/// No box "There is no disk in the drive", which an empty card reader would bring up.
pub fn begin() {
    // SAFETY: a plain setting.
    unsafe { SetErrorMode(SEM_FAILCRITICALERRORS) };
}

/// Windows writes at once to drives that can be pulled out.
pub fn settle(_: &Path) -> Result<(), String> {
    Ok(())
}

/// Windows says it with each file that it can't write.
pub fn is_locked(_: &Path) -> bool {
    false
}

/// A drive, and not a folder that was given a letter.
pub fn is_real(root: &Path) -> bool {
    let mut to = [0u16; 512];
    let letter: String = root.to_string_lossy().chars().take(2).collect();
    // SAFETY: the array outlives the call.
    let n = unsafe { QueryDosDeviceW(&HSTRING::from(letter), Some(&mut to)) } as usize;
    root.parent().is_none() && !String::from_utf16_lossy(&to[..n.min(512)]).starts_with(r"\??\")
}

pub fn all() -> Vec<PathBuf> {
    // SAFETY: plain questions to Windows.
    let there = unsafe { GetLogicalDrives() };
    let letters = (0..26u8).filter(|i| there >> i & 1 == 1).map(|i| format!("{}:\\", (b'A' + i) as char));
    // An iPod may be a "removable" (2) or a "fixed" (3) drive, whatever is in it.
    letters.filter(|d| matches!(unsafe { GetDriveTypeW(&HSTRING::from(d)) }, 2 | 3)).map(PathBuf::from).collect()
}

/// The drive itself, and not a file on it. It has to be closed again.
fn open(root: &Path) -> Result<HANDLE, String> {
    let letter: String = root.to_string_lossy().chars().take(2).collect();
    let share = FILE_SHARE_READ | FILE_SHARE_WRITE;
    // SAFETY: the name outlives the call.
    unsafe { CreateFileW(&HSTRING::from(format!(r"\\.\{letter}")), (GENERIC_READ | GENERIC_WRITE).0, share, None, OPEN_EXISTING, FILE_FLAGS_AND_ATTRIBUTES(0), None) }.map_err(|e| e.message())
}

/// A question to the drive, and room for its answer.
#[repr(C)]
struct Question {
    pass: SCSI_PASS_THROUGH,
    sense: [u8; 32],
    data: [u8; 256],
}

/// One page of what the drive says about itself: "INQUIRY", which changes nothing on it.
fn page(drive: HANDLE, target: u8, page: u8) -> Result<Vec<u8>, String> {
    const MOST: u8 = 252;
    let mut cdb = [0; 16];
    cdb[..6].copy_from_slice(&[0x12, 1, page, 0, MOST, 0]);
    let pass = SCSI_PASS_THROUGH {
        Length: size_of::<SCSI_PASS_THROUGH>() as u16, TargetId: target, CdbLength: 6, SenseInfoLength: 32, DataIn: 1, DataTransferLength: MOST as u32, TimeOutValue: 5,
        DataBufferOffset: offset_of!(Question, data), SenseInfoOffset: offset_of!(Question, sense) as u32, Cdb: cdb, ..Default::default()
    };
    let mut q = Question { pass, sense: [0; 32], data: [0; 256] };
    let (at, size) = ((&raw mut q).cast(), size_of::<Question>() as u32);
    // SAFETY: the question is there until the call is over, and the places and lengths in it are those of its own parts.
    unsafe { DeviceIoControl(drive, IOCTL_SCSI_PASS_THROUGH, Some(at), size, Some(at.cast_const().cast_mut()), size, None, None) }.map_err(|e| e.message())?;
    match q.pass.ScsiStatus {
        // How long it is stands in its fourth byte.
        0 => Ok(q.data[4..][..(q.data[3] as usize).min(MOST as usize - 4)].to_vec()),
        status => Err(say!("it doesn't answer ({})", status)),
    }
}

/// Ask the iPod what it is. Nothing on it is changed; but Windows lets only those ask who might write, too.
pub fn says(root: &Path) -> Result<Said, String> {
    let drive = open(root)?;
    // One page says in which others the list is, up to the first zero.
    let ask = |target| page(drive, target, 0xC0)?.into_iter().take_while(|p| *p != 0).map(|p| page(drive, target, p)).collect::<Result<Vec<_>, _>>();
    let said = ask(0).or_else(|why| ask(1).map_err(|_| why));
    // SAFETY: it was opened above, and nothing uses it any more.
    let _ = unsafe { CloseHandle(drive) };
    said.map(|pages| Said::List(pages.concat()))
}

pub fn eject(root: &Path) -> Result<(), String> {
    let drive = open(root)?;
    // SAFETY: the handle is closed at the end, and the one byte that is passed outlives its call.
    unsafe {
        let does = |what: u32| DeviceIoControl(drive, what, None, 0, None, 0, None, None);
        let _ = FlushFileBuffers(drive);
        // Something may hold it for a moment: the player, or a virus scanner.
        let locked = (0..20).any(|i| {
            std::thread::sleep(Duration::from_millis(if i == 0 { 0 } else { 150 }));
            does(FSCTL_LOCK_VOLUME).is_ok()
        });
        let done = if !locked {
            Err(t("a program is still using it").to_string())
        } else {
            let done = does(FSCTL_DISMOUNT_VOLUME).map_err(|e| e.message());
            let allow = [0u8];
            let _ = DeviceIoControl(drive, IOCTL_STORAGE_MEDIA_REMOVAL, Some(allow.as_ptr().cast()), 1, None, 0, None, None);
            let _ = does(IOCTL_STORAGE_EJECT_MEDIA);
            done
        };
        let _ = CloseHandle(drive);
        done
    }
}

pub fn space(root: &Path) -> Option<(u64, u64)> {
    let (mut free, mut all) = (0, 0);
    // SAFETY: both numbers outlive the call.
    unsafe { GetDiskFreeSpaceExW(&HSTRING::from(root), None, Some(&mut all), Some(&mut free)) }.ok()?;
    Some((free, all))
}

pub fn listen(window: isize, tell: Box<dyn Fn(Sign)>) {
    unsafe extern "system" fn heard(window: HWND, message: u32, w: WPARAM, l: LPARAM, _: usize, tell: usize) -> LRESULT {
        let sign = match message {
            // Came, went, or "something is different".
            WM_DEVICECHANGE if matches!(w.0, 0x8000 | 0x8004 | 0x0007) => Some(Sign::Plugged),
            WM_QUERYENDSESSION => Some(Sign::Leaving),
            _ => None,
        };
        // SAFETY: made below, and never freed.
        sign.into_iter().for_each(unsafe { &*(tell as *const Box<dyn Fn(Sign)>) });
        // SAFETY: what came is passed on as it is.
        unsafe { DefSubclassProc(window, message, w, l) }
    }
    let tell = Box::into_raw(Box::new(tell));
    // SAFETY: a window of this thread; what it calls lives as long as the program.
    let _ = unsafe { SetWindowSubclass(HWND(window as *mut _), Some(heard), 1, tell as usize) };
}
