//! Drives where there is no Windows: which are there, letting go of one, and hearing of new ones.
#![allow(unsafe_code)]

use super::Sign;
use crate::outside::program;
use crate::words::t;
use mixtape_core::put::Said;
use std::collections::HashSet;
use std::ffi::CString;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{LazyLock, Mutex, PoisonError};
use std::time::Duration;

/// A partition with files on it, and the folder where they are to be seen.
#[derive(Debug, PartialEq)]
struct Mount {
    device: PathBuf,
    place: PathBuf,
    /// It can only be read: one that a Mac formatted, or one with errors in it.
    is_locked: bool,
}

pub fn begin() {}

/// Those an iPod can be: a server's folder isn't asked, it may take for ever to answer.
fn mounts() -> Vec<Mount> {
    read(&std::fs::read("/proc/self/mounts").unwrap_or_default())
}

/// Each line: the device, the folder, what kind it is, how it is opened, and more. A space in a name is written "\040".
fn read(table: &[u8]) -> Vec<Mount> {
    let plain = |word: &[u8]| {
        let (mut out, mut i) = (vec![], 0);
        while i < word.len() {
            let number = word.get(i + 1..i + 4).and_then(|n| u8::from_str_radix(std::str::from_utf8(n).ok()?, 8).ok());
            match number.filter(|_| word[i] == b'\\') {
                Some(n) => (out.push(n), i += 4).1,
                None => (out.push(word[i]), i += 1).1,
            }
        }
        PathBuf::from(std::ffi::OsString::from_vec(out))
    };
    let line = |line: &[u8]| {
        let mut words = line.split(|b| *b == b' ');
        let (device, place, kind) = (words.next()?, words.next()?, words.next()?);
        let is_one = device.starts_with(b"/dev/") && [&b"vfat"[..], b"msdos", b"exfat", b"hfs", b"hfsplus", b"fuseblk"].contains(&kind);
        let is_locked = words.next().is_some_and(|how| how.split(|b| *b == b',').any(|w| w == b"ro"));
        is_one.then(|| Mount { device: plain(device), place: plain(place), is_locked })
    };
    table.split(|b| *b == b'\n').filter_map(line).collect()
}

/// A drive, and not a folder that is only taken for one.
pub fn is_real(root: &Path) -> bool {
    mounts().iter().any(|m| m.place == root)
}

pub fn is_locked(root: &Path) -> bool {
    mounts().iter().any(|m| m.place == root && m.is_locked)
}

/// Whatever was written to this drive is on it when this comes back: it may be pulled out right after it says "done".
pub fn settle(root: &Path) -> Result<(), String> {
    let folder = std::fs::File::open(root).map_err(|e| e.to_string())?;
    // SAFETY: the folder is open meanwhile.
    match unsafe { libc::syncfs(std::os::fd::AsRawFd::as_raw_fd(&folder)) } {
        0 => Ok(()),
        _ => Err(std::io::Error::last_os_error().to_string()),
    }
}

pub fn all() -> Vec<PathBuf> {
    open_new_ones();
    mounts().into_iter().map(|m| m.place).collect()
}

/// Not every desktop shows a drive's files by itself when it is plugged in (the Steam Deck's doesn't). So an iPod's are
/// asked for, once each time it comes: one that was ejected must stay so.
fn open_new_ones() {
    static KNOWN: LazyLock<Mutex<HashSet<PathBuf>>> = LazyLock::new(Mutex::default);
    let there = apples();
    let mut known = KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
    known.retain(|d| there.contains(d));
    let open: Vec<PathBuf> = mounts().into_iter().map(|m| m.device).collect();
    for device in there {
        if known.insert(device.clone()) && !open.contains(&device) && super::may_look_for_drives() {
            // Most desktops do it themselves a moment later.
            std::thread::sleep(Duration::from_millis(1500));
            if !mounts().iter().any(|m| m.device == device) {
                let _ = udisks(&["mount", "--no-user-interaction", "-b"], &device);
            }
        }
    }
}

/// The partitions of Apple's players that are plugged in.
fn apples() -> Vec<PathBuf> {
    let list = |folder: &Path| std::fs::read_dir(folder).into_iter().flatten().flatten().map(|e| e.path()).collect::<Vec<_>>();
    let says = |file: PathBuf| std::fs::read_to_string(file).unwrap_or_default().trim().to_string();
    let is_ipod = |disk: &PathBuf| says(disk.join("device/vendor")) == "Apple" && says(disk.join("device/model")).starts_with("iPod");
    let disks = list(Path::new("/sys/block")).into_iter().filter(is_ipod);
    let parts = disks.flat_map(|d| list(&d)).filter(|p| p.join("partition").is_file() && says(p.join("size")).parse().is_ok_and(|n: u64| n > 200_000));
    parts.filter_map(|p| Some(Path::new("/dev").join(p.file_name()?))).collect()
}

/// The program that may do this for the person who sits here, without a password.
fn udisks(what: &[&str], device: &Path) -> Result<(), String> {
    let done = program("udisksctl").args(what).arg(device).env("LC_ALL", "C").stdin(Stdio::null()).output();
    let done = done.map_err(|e| e.to_string())?;
    if done.status.success() { Ok(()) } else { Err(String::from_utf8_lossy(&done.stderr).trim().to_string()) }
}

/// Ask the iPod what it is. The whole list may only be asked for by an administrator; but its number on the cable is
/// what is missing: the FireWire GUID.
pub fn says(root: &Path) -> Result<Said, String> {
    let mount = mounts().into_iter().find(|m| m.place == root).ok_or(t("it isn't there any more"))?;
    let place = std::fs::canonicalize(Path::new("/sys/class/block").join(mount.device.file_name().unwrap_or_default())).map_err(|e| e.to_string())?;
    let read = |folder: &Path, name: &str| std::fs::read_to_string(folder.join(name)).unwrap_or_default().trim().to_string();
    let number = place.ancestors().find(|f| read(f, "idVendor") == "05ac").map(|f| read(f, "serial"));
    let guid = number.and_then(|n| Some(n.get(..16)?.to_ascii_uppercase())).filter(|n| n.bytes().all(|b| b.is_ascii_hexdigit()));
    guid.map(Said::Guid).ok_or(t("it doesn't say its ID").into())
}

pub fn eject(root: &Path) -> Result<(), String> {
    let device = mounts().into_iter().find(|m| m.place == root).map(|m| m.device).ok_or(t("it isn't there any more"))?;
    settle(root)?;
    // Something may hold it for a moment: the player, or the desktop's own search.
    let mut done = Err(String::new());
    for i in 0..20 {
        std::thread::sleep(Duration::from_millis(if i == 0 { 0 } else { 150 }));
        done = udisks(&["unmount", "--no-user-interaction", "-b"], &device);
        match &done {
            Err(why) if why.contains("busy") => {}
            _ => break,
        }
    }
    if let Err(why) = done {
        return Err(if why.contains("busy") { t("a program is still using it").into() } else { why });
    }
    // The whole drive, so that the iPod says it can be unplugged. All was written, so it is no harm if this fails.
    let name = device.file_name().unwrap_or_default();
    if let Some(disk) = std::fs::canonicalize(Path::new("/sys/class/block").join(name)).ok().and_then(|p| Some(Path::new("/dev").join(p.parent()?.file_name()?))) {
        let _ = udisks(&["power-off", "--no-user-interaction", "-b"], &disk);
    }
    Ok(())
}

/// How many bytes are free, and how many there are.
pub fn space(root: &Path) -> Option<(u64, u64)> {
    let path = CString::new(root.as_os_str().as_bytes()).ok()?;
    // SAFETY: zeros are a good value for it, it is only numbers.
    let mut said: libc::statvfs = unsafe { std::mem::zeroed() };
    // SAFETY: the path ends with a zero, and both outlive the call.
    if unsafe { libc::statvfs(path.as_ptr(), &mut said) } != 0 {
        return None;
    }
    let each = said.f_frsize as u64;
    Some((said.f_bavail as u64 * each, said.f_blocks as u64 * each))
}

/// Signs that the computer stops, or that this program is to. They wait for [`listen`]; so this has to come before any
/// thread is made.
fn endings() -> libc::sigset_t {
    // SAFETY: the set is made by the first call, and only then used.
    unsafe {
        let mut all: libc::sigset_t = std::mem::zeroed();
        libc::sigemptyset(&mut all);
        [libc::SIGTERM, libc::SIGINT, libc::SIGHUP].iter().for_each(|s| _ = libc::sigaddset(&mut all, *s));
        all
    }
}

pub fn hold_endings() {
    // SAFETY: a plain call with a set of ours.
    unsafe { libc::pthread_sigmask(libc::SIG_BLOCK, &endings(), std::ptr::null_mut()) };
}

/// In a program that is started from here, before it begins.
pub fn let_endings_through() {
    // SAFETY: as above.
    unsafe { libc::pthread_sigmask(libc::SIG_UNBLOCK, &endings(), std::ptr::null_mut()) };
}

/// `tell` hears of drives that come and go, and that the computer is about to stop.
pub fn listen(tell: Box<dyn Fn(Sign) + Send>) {
    let tell = std::sync::Arc::new(Mutex::new(tell));
    let say = move |sign: Sign| tell.lock().unwrap_or_else(PoisonError::into_inner)(sign);
    let also = say.clone();
    let start = |name: &str, what: Box<dyn FnOnce() + Send>| drop(std::thread::Builder::new().name(name.into()).spawn(what));
    start("endings", Box::new(move || {
        let (all, mut one) = (endings(), 0);
        // SAFETY: it waits for one of these, and writes which.
        while unsafe { libc::sigwait(&all, &mut one) } == 0 {
            also(Sign::Leaving);
        }
    }));
    start("drives", Box::new(move || {
        let look = || (std::fs::read("/proc/self/mounts").unwrap_or_default(), apples());
        let mut before = look();
        loop {
            std::thread::sleep(Duration::from_secs(2));
            let now = look();
            if now != before {
                before = now;
                say(Sign::Plugged);
            }
        }
    }));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_table_of_drives() {
        let table = b"sysfs /sys sysfs rw 0 0\n/dev/nvme0n1p2 / ext4 rw 0 0\n/dev/sdb2 /run/media/deck/My\\040iPod vfat rw,nosuid 0 0\nserver:/music /mnt/music nfs4 rw 0 0\n/dev/sdc3 /media/a\\134b hfsplus ro 0 0\nshort\n";
        let of = |device: &str, place: &str, is_locked| Mount { device: device.into(), place: place.into(), is_locked };
        assert_eq!(read(table), [of("/dev/sdb2", "/run/media/deck/My iPod", false), of("/dev/sdc3", "/media/a\\b", true)]);
        assert!(settle(&std::env::temp_dir()).is_ok() && settle(Path::new("/there/is/no/such")).is_err());
        assert!(read(b"").is_empty() && !is_real(&std::env::temp_dir()));
        let (free, all) = space(&std::env::temp_dir()).unwrap();
        assert!(free <= all && all > 1 << 20 && space(Path::new("/there/is/no/such")).is_none());
    }
}
